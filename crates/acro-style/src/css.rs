use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use acro_dom::{Attribute, Document, ElementData, NodeKind};
use acro_foundation::{Cursor, NodeId};

use crate::{
    AlignContent, AlignItems, AlignSelf, BackgroundClip, BorderStyle, BoxSizing, CaretColor, Color,
    Display, FlexBasis, FlexDirection, FlexWrap, Hyphens, JustifyContent, LengthPercentage,
    LineBreak, MAX_LETTER_SPACING_PX, MAX_OUTLINE_OFFSET_PX, MAX_OUTLINE_WIDTH_PX,
    MAX_WORD_SPACING_PX, MediaViewport, ObjectFit, ObjectPosition, OutlineStyle, Overflow,
    OverflowWrap, OverscrollBehavior, OverscrollBehaviorValue, PointerEvents, Position,
    ScrollbarColorValue, ScrollbarWidth, ScrollbarWidthValue, TextAlign, TextAlignLast,
    TextDecorationLine, TextDecorationStyle, TextJustify, TextTransform, TextTransformCase,
    TextTransformComponents, UserSelect, VerticalAlign, Visibility, WhiteSpace, WordBreak,
};

pub(super) const MAX_STYLESHEET_BYTES: usize = 1024 * 1024;
const MAX_AUTHOR_RULES: usize = 4_096;
const MAX_MEDIA_NESTING: usize = 8;
pub(super) const MAX_GENERAL_SIBLING_SELECTORS: usize = u64::BITS as usize;
const LANGUAGE_SOURCE_READY_BITS: usize = 64;
const HOVERED_NODE_BITS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Property {
    Color(Color),
    ColorCurrentColor,
    ColorInherit,
    Opacity(f32),
    CaretColor(CaretColor),
    BackgroundColor(Option<Color>),
    BackgroundColorInherit,
    BackgroundShorthand(Option<Color>),
    BackgroundShorthandInherit,
    BackgroundClip(BackgroundClip),
    BackgroundClipInherit,
    TextDecorationLine(TextDecorationLine),
    TextDecorationStyle(TextDecorationStyle),
    TextDecorationColor(Option<Color>), // None represents currentColor.
    OutlineInherit,
    OutlineShorthand(OutlineShorthandValue),
    OutlineColor(Option<Color>),
    OutlineColorInherit,
    OutlineStyle(OutlineStyle),
    OutlineStyleInherit,
    OutlineWidth(OutlineLengthValue),
    OutlineWidthInherit,
    OutlineOffset(OutlineLengthValue),
    OutlineOffsetInherit,
    BorderInherit,
    BorderTopInherit,
    BorderRightInherit,
    BorderBottomInherit,
    BorderLeftInherit,
    BorderColor([Option<Color>; 4]),
    BorderColorInherit,
    BorderTopColor(Option<Color>),
    BorderTopColorInherit,
    BorderRightColor(Option<Color>),
    BorderRightColorInherit,
    BorderBottomColor(Option<Color>),
    BorderBottomColorInherit,
    BorderLeftColor(Option<Color>),
    BorderLeftColorInherit,
    BorderStyles([BorderStyle; 4]),
    BorderStylesInherit,
    BorderTopStyle(BorderStyle),
    BorderTopStyleInherit,
    BorderRightStyle(BorderStyle),
    BorderRightStyleInherit,
    BorderBottomStyle(BorderStyle),
    BorderBottomStyleInherit,
    BorderLeftStyle(BorderStyle),
    BorderLeftStyleInherit,
    BorderWidths([f32; 4]),
    BorderWidthsInherit,
    BorderTopWidth(SpacingLength),
    BorderTopWidthInherit,
    BorderRightWidth(SpacingLength),
    BorderRightWidthInherit,
    BorderBottomWidth(SpacingLength),
    BorderBottomWidthInherit,
    BorderLeftWidth(SpacingLength),
    BorderLeftWidthInherit,
    BorderRadiusInherit,
    BorderTopLeftRadiusInherit,
    BorderTopRightRadiusInherit,
    BorderBottomRightRadiusInherit,
    BorderBottomLeftRadiusInherit,
    BorderRadius([RadiusPairValue; 4]),
    BorderTopLeftRadius(RadiusPairValue),
    BorderTopRightRadius(RadiusPairValue),
    BorderBottomRightRadius(RadiusPairValue),
    BorderBottomLeftRadius(RadiusPairValue),
    Display(Display),
    DisplayInherit,
    FlexDirection(FlexDirection),
    FlexDirectionInherit,
    FlexWrap(FlexWrap),
    FlexWrapInherit,
    Order(i32),
    OrderInherit,
    FlexFlow {
        direction: FlexDirection,
        wrap: FlexWrap,
    },
    FlexFlowInherit,
    FlexShorthand {
        grow: f32,
        shrink: f32,
        basis: FlexBasis,
    },
    FlexShorthandInherit,
    FlexBasis(FlexBasis),
    FlexBasisInherit,
    FlexGrow(f32),
    FlexGrowInherit,
    FlexShrink(f32),
    FlexShrinkInherit,
    Visibility(Visibility),
    PointerEvents(PointerEvents),
    UserSelect(UserSelect),
    Overflow {
        x: Overflow,
        y: Overflow,
    },
    OverflowX(Overflow),
    OverflowY(Overflow),
    OverscrollBehavior {
        x: OverscrollBehaviorValue,
        y: OverscrollBehaviorValue,
    },
    OverscrollBehaviorX(OverscrollBehaviorValue),
    OverscrollBehaviorY(OverscrollBehaviorValue),
    ScrollbarWidth(ScrollbarWidthValue),
    ScrollbarColor(ScrollbarColorValue),
    JustifyContent(JustifyContent),
    JustifyContentInherit,
    AlignContent(AlignContent),
    AlignContentInherit,
    AlignItems(AlignItems),
    AlignItemsInherit,
    AlignSelf(AlignSelf),
    AlignSelfInherit,
    GapShorthand(GapValue, GapValue),
    RowGap(GapValue),
    ColumnGap(GapValue),
    Cursor(Cursor),
    BoxSizing(BoxSizing),
    ObjectFit(ObjectFit),
    ObjectPosition(ObjectPosition),
    TextAlign(TextAlign),
    TextAlignJustifyAll,
    TextAlignLast(TextAlignLast),
    TextJustify(TextJustify),
    TextJustifyInherit,
    TextIndent(TextIndentValue),
    WordSpacing(WordSpacingValue),
    LetterSpacing(LetterSpacingValue),
    WhiteSpace(WhiteSpace),
    TextTransform(TextTransform),
    TextTransformComponents(TextTransformComponents),
    TextTransformInherit,
    TabSize(TabSizeValue),
    OverflowWrap(OverflowWrap),
    WordBreak(WordBreak),
    LineBreak(LineBreak),
    LineBreakInherit,
    Hyphens(Hyphens),
    HyphensInherit,
    VerticalAlign(VerticalAlign),
    Position(Position),
    Left(Option<f32>),
    Right(Option<f32>),
    Top(Option<f32>),
    Bottom(Option<f32>),
    LeftPercentage(f32),
    RightPercentage(f32),
    TopPercentage(f32),
    BottomPercentage(f32),
    FontSize(FontSizeValue),
    FontSizeInherit,
    LineHeight(LineHeightValue),
    LineHeightInherit,
    FontWeight(FontWeightValue),
    FontWeightInherit,
    Italic(bool),
    ItalicInherit,
    Width(Option<LengthPercentage>),
    Height(Option<f32>),
    MinWidth(LengthPercentage),
    MaxWidth(Option<LengthPercentage>),
    MinHeight(f32),
    MaxHeight(Option<f32>),
    MarginTop(SpacingLength),
    MarginRight(SpacingLength),
    MarginBottom(SpacingLength),
    MarginLeft(SpacingLength),
    PaddingTop(SpacingLength),
    PaddingRight(SpacingLength),
    PaddingBottom(SpacingLength),
    PaddingLeft(SpacingLength),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum SpacingLength {
    Absolute(f32),
    Em(f32),
    Rem(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum GapValue {
    Length(f32),
    Percentage(f32),
    Em(f32),
    Rem(f32),
    Calculation(RelativeLengthCalculation),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TextIndentValue {
    pub(super) value: TextIndentLength,
    pub(super) each_line: bool,
    pub(super) hanging: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum TextIndentLength {
    Length(f32),
    Percentage(f32),
    Em(f32),
    Rem(f32),
    Calculation(TextIndentCalculation),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct TextIndentCalculation {
    pub(super) length: RelativeLengthCalculation,
    pub(super) percentage: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum TabSizeValue {
    Number(f32),
    Length(f32),
    Em(f32),
    Rem(f32),
    Calculation(RelativeLengthCalculation),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum WordSpacingValue {
    Normal,
    Length(SpacingLength),
    Calculation(RelativeLengthCalculation),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum LetterSpacingValue {
    Normal,
    Length(SpacingLength),
    Calculation(RelativeLengthCalculation),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct RelativeLengthCalculation {
    pub(super) absolute_px: f64,
    pub(super) element_font_scale: f64,
    pub(super) root_font_scale: f64,
}

impl RelativeLengthCalculation {
    fn combine(left: Self, right: Self, subtract: bool) -> Option<Self> {
        let sign = if subtract { -1.0 } else { 1.0 };
        let combined = Self {
            absolute_px: left.absolute_px + sign * right.absolute_px,
            element_font_scale: left.element_font_scale + sign * right.element_font_scale,
            root_font_scale: left.root_font_scale + sign * right.root_font_scale,
        };
        (combined.absolute_px.is_finite()
            && combined.element_font_scale.is_finite()
            && combined.root_font_scale.is_finite())
        .then_some(combined)
    }
}

impl TextIndentCalculation {
    fn combine(left: Self, right: Self, subtract: bool) -> Option<Self> {
        let sign = if subtract { -1.0 } else { 1.0 };
        let percentage = left.percentage + sign * right.percentage;
        let combined = Self {
            length: RelativeLengthCalculation::combine(left.length, right.length, subtract)?,
            percentage,
        };
        combined.percentage.is_finite().then_some(combined)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum OutlineLengthValue {
    Absolute(f32),
    Em(f32),
    Rem(f32),
    Calculation(RelativeLengthCalculation),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct OutlineShorthandValue {
    pub(super) width: OutlineLengthValue,
    pub(super) style: OutlineStyle,
    pub(super) color: Option<Color>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum RadiusComponent {
    Length(f32),
    Percentage(f32),
    Em(f32),
    Rem(f32),
    Calculation(RelativeLengthCalculation),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct RadiusPairValue {
    pub(super) horizontal: RadiusComponent,
    pub(super) vertical: RadiusComponent,
}

impl RadiusPairValue {
    pub(super) const ZERO: Self = Self {
        horizontal: RadiusComponent::Length(0.0),
        vertical: RadiusComponent::Length(0.0),
    };

    const fn new(horizontal: RadiusComponent, vertical: RadiusComponent) -> Self {
        Self {
            horizontal,
            vertical,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum FontSizeValue {
    Length(f32),
    Percentage(f32),
    Em(f32),
    Rem(f32),
    AbsoluteKeyword(AbsoluteFontSizeKeyword),
    RelativeKeyword(RelativeFontSizeKeyword),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum FontWeightValue {
    Number(u16),
    Bolder,
    Lighter,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum AbsoluteFontSizeKeyword {
    XxSmall,
    XSmall,
    Small,
    Medium,
    Large,
    XLarge,
    XxLarge,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum RelativeFontSizeKeyword {
    Larger,
    Smaller,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum LineHeightValue {
    Normal,
    Number(f32),
    Length(f32),
    Percentage(f32),
    Em(f32),
    Rem(f32),
    Calculation(LineHeightCalculation),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct LineHeightCalculation {
    pub(super) absolute_px: f64,
    pub(super) element_font_scale: f64,
    pub(super) root_font_scale: f64,
}

impl LineHeightCalculation {
    fn combine(self, other: Self, subtract: bool) -> Option<Self> {
        let sign = if subtract { -1.0 } else { 1.0 };
        let result = Self {
            absolute_px: self.absolute_px + other.absolute_px * sign,
            element_font_scale: self.element_font_scale + other.element_font_scale * sign,
            root_font_scale: self.root_font_scale + other.root_font_scale * sign,
        };
        (result.absolute_px.is_finite()
            && result.element_font_scale.is_finite()
            && result.root_font_scale.is_finite())
        .then_some(result)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Specificity(u16, u16, u16);

#[derive(Clone, Debug)]
pub(super) struct Selector {
    compounds: Vec<CompoundSelector>,
    combinators: Vec<Combinator>,
    specificity: Specificity,
    general_sibling_slot: Option<u8>,
    target: SelectorTarget,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum SelectorTarget {
    #[default]
    Element,
    Placeholder,
}

#[derive(Clone, Debug)]
struct CompoundSelector {
    tag_name: Option<Box<str>>,
    universal: bool,
    ids: Vec<Box<str>>,
    classes: Vec<Box<str>>,
    first_child_count: u16,
    last_child_count: u16,
    only_child_count: u16,
    root_count: u16,
    empty_count: u16,
    hover_count: u16,
    focus_count: u16,
    focus_visible_count: u16,
    focus_within_count: u16,
    active_count: u16,
    target_count: u16,
    link_count: u16,
    visited_count: u16,
    enabled_count: u16,
    disabled_count: u16,
    checked_count: u16,
    indeterminate_count: u16,
    required_count: u16,
    optional_count: u16,
    placeholder_shown_count: u16,
    read_only_count: u16,
    read_write_count: u16,
    nth_children: Vec<NthChild>,
    nth_last_children: Vec<NthChild>,
    of_type_selectors: Vec<OfTypeSelector>,
    language_tags: Vec<Box<str>>,
    attribute_selectors: Vec<AttributeSelector>,
    not_selectors: Box<[SimpleSelector]>,
}

#[derive(Clone, Debug)]
enum SimpleSelector {
    Type(Box<str>),
    Universal,
    Id(Box<str>),
    Class(Box<str>),
    Attribute(AttributeSelector),
    FirstChild,
    LastChild,
    OnlyChild,
    Root,
    Empty,
    NthChild(NthChild),
    NthLastChild(NthChild),
    OfType(OfTypeSelector),
    Lang(Box<str>),
    Hover,
    Focus,
    FocusVisible,
    FocusWithin,
    Active,
    Target,
    Link,
    Visited,
    Enabled,
    Disabled,
    Checked,
    Indeterminate,
    Required,
    Optional,
    PlaceholderShown,
    ReadOnly,
    ReadWrite,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum AttributeOperator {
    Equals,
    Includes,
    DashMatch,
    Prefix,
    Suffix,
    Substring,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum AttributeCaseMode {
    #[default]
    Sensitive,
    AsciiInsensitive,
}

#[derive(Clone, Debug)]
struct AttributeSelector {
    name: Box<str>,
    operator: Option<AttributeOperator>,
    value: Box<str>,
    case_mode: AttributeCaseMode,
}

impl AttributeSelector {
    fn matches(&self, attribute: &Attribute) -> bool {
        if !attribute.name.eq_ignore_ascii_case(&self.name) {
            return false;
        }
        let Some(operator) = self.operator else {
            return true;
        };
        let actual = attribute.value.as_ref();
        let expected = self.value.as_ref();
        match operator {
            AttributeOperator::Equals => self.equals(actual, expected),
            AttributeOperator::Includes => {
                !expected.is_empty()
                    && !contains_css_whitespace(expected)
                    && split_css_whitespace(actual).any(|token| self.equals(token, expected))
            }
            AttributeOperator::DashMatch => {
                self.equals(actual, expected)
                    || self
                        .strip_prefix(actual, expected)
                        .is_some_and(|suffix| suffix.starts_with('-'))
            }
            AttributeOperator::Prefix => {
                !expected.is_empty() && self.strip_prefix(actual, expected).is_some()
            }
            AttributeOperator::Suffix => {
                !expected.is_empty() && self.strip_suffix(actual, expected).is_some()
            }
            AttributeOperator::Substring => !expected.is_empty() && self.contains(actual, expected),
        }
    }

    fn equals(&self, actual: &str, expected: &str) -> bool {
        match self.case_mode {
            AttributeCaseMode::Sensitive => actual == expected,
            AttributeCaseMode::AsciiInsensitive => actual.eq_ignore_ascii_case(expected),
        }
    }

    fn strip_prefix<'a>(&self, actual: &'a str, expected: &str) -> Option<&'a str> {
        let prefix = actual.get(..expected.len())?;
        self.equals(prefix, expected)
            .then(|| &actual[expected.len()..])
    }

    fn strip_suffix<'a>(&self, actual: &'a str, expected: &str) -> Option<&'a str> {
        let start = actual.len().checked_sub(expected.len())?;
        let suffix = actual.get(start..)?;
        self.equals(suffix, expected).then(|| &actual[..start])
    }

    fn contains(&self, actual: &str, expected: &str) -> bool {
        actual
            .as_bytes()
            .windows(expected.len())
            .any(|window| match self.case_mode {
                AttributeCaseMode::Sensitive => window == expected.as_bytes(),
                AttributeCaseMode::AsciiInsensitive => {
                    window.eq_ignore_ascii_case(expected.as_bytes())
                }
            })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct NthChild {
    a: i64,
    b: i64,
}

impl NthChild {
    fn matches_position(self, position: u16) -> bool {
        let difference = i128::from(position) - i128::from(self.b);
        if self.a == 0 {
            return difference == 0;
        }
        difference % i128::from(self.a) == 0 && difference / i128::from(self.a) >= 0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum OfTypeSelector {
    First,
    Last,
    Only,
    Nth(NthChild),
    NthLast(NthChild),
}

#[derive(Clone, Copy, Eq)]
struct AsciiInsensitiveTagName<'a>(&'a str);

impl PartialEq for AsciiInsensitiveTagName<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.0.eq_ignore_ascii_case(other.0)
    }
}

impl Hash for AsciiInsensitiveTagName<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.len().hash(state);
        for byte in self.0.bytes() {
            byte.to_ascii_lowercase().hash(state);
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Combinator {
    Descendant,
    Child,
    AdjacentSibling,
    GeneralSibling,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
struct GeneralSiblingPrefix {
    rule_index: usize,
    selector_index: usize,
    slot: u8,
}

// A scratch value is used with one immutable document during a style pass.
#[derive(Default)]
pub(super) struct SelectorMatchScratch {
    ancestors: Vec<NodeId>,
    cumulative: Vec<bool>,
    previous: Vec<bool>,
    current: Vec<bool>,
    previous_element_siblings: Vec<Option<NodeId>>,
    previous_element_siblings_ready: bool,
    general_sibling_prefix_masks: Vec<u64>,
    general_sibling_prefix_candidates: Vec<GeneralSiblingPrefix>,
    last_element_children: Vec<u64>,
    last_element_children_ready: bool,
    element_child_positions: Vec<u16>,
    element_child_positions_ready: bool,
    element_child_positions_from_end: Vec<u16>,
    element_child_positions_from_end_ready: bool,
    element_type_positions: Vec<u16>,
    element_type_positions_ready: bool,
    element_type_positions_from_end: Vec<u16>,
    element_type_positions_from_end_ready: bool,
    language_sources: Vec<Option<NodeId>>,
    language_source_ready: Vec<u64>,
    hovered_elements: Vec<u64>,
    focus_target: Option<NodeId>,
    focus_visible_target: Option<NodeId>,
    focus_within_elements: Vec<u64>,
    focus_within_elements_ready: bool,
    disabled_fieldset_ancestors: Vec<u64>,
    nearest_disabled_select_ancestors: Vec<u64>,
    nearest_disabled_optgroup_ancestors: Vec<u64>,
    disabled_state_ready: bool,
    disabled_state_stack: Vec<NodeId>,
    checked_options: Vec<u64>,
    checked_options_ready: bool,
    option_list_stack: Vec<(NodeId, bool, bool)>,
    active_target: Option<NodeId>,
    active_elements: Vec<u64>,
    active_elements_ready: bool,
    target_target: Option<NodeId>,
}

impl SelectorMatchScratch {
    fn has_previous_general_sibling(&self, document: &Document, node_id: NodeId, slot: u8) -> bool {
        let Some(parent_id) = document.node(node_id).and_then(|node| node.parent()) else {
            return false;
        };
        self.general_sibling_prefix_masks
            .get(parent_id.index())
            .is_some_and(|mask| mask & (1_u64 << slot) != 0)
    }

    fn mark_general_sibling_prefix(&mut self, document: &Document, parent_id: NodeId, slot: u8) {
        if self.general_sibling_prefix_masks.is_empty() {
            self.general_sibling_prefix_masks.resize(document.len(), 0);
        }
        if let Some(mask) = self.general_sibling_prefix_masks.get_mut(parent_id.index()) {
            *mask |= 1_u64 << slot;
        }
    }

    pub(super) fn set_interaction_targets(
        &mut self,
        document: &Document,
        targets: crate::StyleInteractionState,
    ) {
        self.set_hover_target(document, targets.hover_target);
        self.set_focus_target(document, targets.focus_target);
        self.focus_visible_target = targets.focus_visible_target.filter(|node_id| {
            self.focus_target == Some(*node_id)
                && document
                    .node(*node_id)
                    .is_some_and(|node| matches!(node.kind(), NodeKind::Element(_)))
        });
        self.active_target = targets.active_target.filter(|node_id| {
            document
                .node(*node_id)
                .is_some_and(|node| matches!(node.kind(), NodeKind::Element(_)))
        });
        self.active_elements_ready = false;
        self.target_target = targets.target_target.filter(|node_id| {
            document
                .node(*node_id)
                .is_some_and(|node| matches!(node.kind(), NodeKind::Element(_)))
        });
    }

    pub(super) fn set_hover_target(&mut self, document: &Document, target: Option<NodeId>) {
        let Some(target) = target.filter(|node_id| document.node(*node_id).is_some()) else {
            self.hovered_elements.clear();
            return;
        };
        self.hovered_elements
            .resize(document.len().div_ceil(HOVERED_NODE_BITS), 0);
        self.hovered_elements.fill(0);
        let mut current = Some(target);
        while let Some(node_id) = current {
            let Some(node) = document.node(node_id) else {
                break;
            };
            if matches!(node.kind(), NodeKind::Element(_)) {
                let index = node_id.index();
                if let Some(bits) = self.hovered_elements.get_mut(index / HOVERED_NODE_BITS) {
                    *bits |= 1_u64 << (index % HOVERED_NODE_BITS);
                }
            }
            current = node.parent();
        }
    }

    fn is_hovered(&self, node_id: NodeId) -> bool {
        self.hovered_elements
            .get(node_id.index() / HOVERED_NODE_BITS)
            .is_some_and(|bits| bits & (1_u64 << (node_id.index() % HOVERED_NODE_BITS)) != 0)
    }

    fn set_focus_target(&mut self, document: &Document, target: Option<NodeId>) {
        self.focus_target = target.filter(|node_id| {
            document
                .node(*node_id)
                .is_some_and(|node| matches!(node.kind(), NodeKind::Element(_)))
        });
        self.focus_within_elements_ready = false;
        if self.focus_target.is_none() {
            self.focus_within_elements.clear();
        }
    }

    fn is_focused(&self, node_id: NodeId) -> bool {
        self.focus_target == Some(node_id)
    }

    fn is_focus_visible(&self, node_id: NodeId) -> bool {
        self.focus_visible_target == Some(node_id)
    }

    fn is_focus_within(&mut self, document: &Document, node_id: NodeId) -> bool {
        if !self.focus_within_elements_ready {
            self.focus_within_elements.clear();
            if let Some(mut current) = self.focus_target {
                self.focus_within_elements
                    .resize(document.len().div_ceil(HOVERED_NODE_BITS), 0);
                self.focus_within_elements.fill(0);
                while let Some(node) = document.node(current) {
                    if matches!(node.kind(), NodeKind::Element(_)) {
                        let index = current.index();
                        if let Some(bits) = self
                            .focus_within_elements
                            .get_mut(index / HOVERED_NODE_BITS)
                        {
                            *bits |= 1_u64 << (index % HOVERED_NODE_BITS);
                        }
                    }
                    let Some(parent) = node.parent() else {
                        break;
                    };
                    current = parent;
                }
            }
            self.focus_within_elements_ready = true;
        }
        self.focus_within_elements
            .get(node_id.index() / HOVERED_NODE_BITS)
            .is_some_and(|bits| bits & (1_u64 << (node_id.index() % HOVERED_NODE_BITS)) != 0)
    }

    fn matches_enabled_state(
        &mut self,
        document: &Document,
        node_id: NodeId,
        element: &ElementData,
        enabled: bool,
    ) -> bool {
        if !is_enableable_element(element) {
            return false;
        }

        if has_disabled_attribute(element) {
            return !enabled;
        }
        self.ensure_disabled_state(document);
        let is_disabled = if element.tag_name.eq_ignore_ascii_case("option") {
            selector_bit_is_set(&self.nearest_disabled_select_ancestors, node_id)
                || selector_bit_is_set(&self.nearest_disabled_optgroup_ancestors, node_id)
        } else if element.tag_name.eq_ignore_ascii_case("optgroup") {
            selector_bit_is_set(&self.nearest_disabled_select_ancestors, node_id)
        } else {
            selector_bit_is_set(&self.disabled_fieldset_ancestors, node_id)
        };
        is_disabled != enabled
    }

    fn matches_checked_state(
        &mut self,
        document: &Document,
        node_id: NodeId,
        element: &ElementData,
    ) -> bool {
        if element.tag_name.eq_ignore_ascii_case("input") {
            let checked = document.input_checkedness(node_id).unwrap_or(false);
            if !checked {
                return false;
            }
            return !has_input_type(element, "checkbox")
                || document.input_indeterminate(node_id) != Some(true);
        }
        if !element.tag_name.eq_ignore_ascii_case("option") {
            return false;
        }

        self.ensure_checked_options(document);
        selector_bit_is_set(&self.checked_options, node_id)
    }

    fn matches_indeterminate_state(
        &self,
        document: &Document,
        node_id: NodeId,
        element: &ElementData,
    ) -> bool {
        if element.tag_name.eq_ignore_ascii_case("input") {
            if has_input_type(element, "checkbox") {
                return document.input_indeterminate(node_id) == Some(true);
            }
            if has_input_type(element, "radio") {
                return document.radio_group_has_checked_member(node_id) == Some(false);
            }
            return false;
        }
        element.tag_name.eq_ignore_ascii_case("progress")
            && !element
                .attributes
                .iter()
                .any(|attribute| attribute.name.eq_ignore_ascii_case("value"))
    }

    fn ensure_checked_options(&mut self, document: &Document) {
        if self.checked_options_ready {
            return;
        }

        self.checked_options.clear();
        self.checked_options
            .resize(document.len().div_ceil(HOVERED_NODE_BITS), 0);
        for node_id in document.node_ids() {
            if document.node(node_id).is_some_and(|node| {
                matches!(node.kind(), NodeKind::Element(element)
                    if element.tag_name.eq_ignore_ascii_case("option")
                        && has_selected_attribute(element))
            }) {
                set_selector_bit(&mut self.checked_options, node_id, true);
            }
        }

        for select_id in document.node_ids() {
            let Some(NodeKind::Element(select)) = document.node(select_id).map(|node| node.kind())
            else {
                continue;
            };
            if !select.tag_name.eq_ignore_ascii_case("select") || has_multiple_attribute(select) {
                continue;
            }

            let mut last_selected = None;
            let mut first_enabled = None;
            let selectedness_is_dirty =
                document.select_selected_option_is_dirty(select_id) == Some(true);
            let selected_override = selectedness_is_dirty
                .then(|| document.select_selected_option(select_id))
                .flatten();
            self.option_list_stack.clear();
            if let Some(first_child) = document.node(select_id).and_then(|node| node.first_child())
            {
                self.option_list_stack.push((first_child, false, false));
            }

            while let Some((node_id, inside_optgroup, disabled_optgroup)) =
                self.option_list_stack.pop()
            {
                let Some(node) = document.node(node_id) else {
                    continue;
                };
                if let Some(next_sibling) = node.next_sibling() {
                    self.option_list_stack
                        .push((next_sibling, inside_optgroup, disabled_optgroup));
                }
                let NodeKind::Element(element) = node.kind() else {
                    continue;
                };

                let is_option = element.tag_name.eq_ignore_ascii_case("option");
                let is_optgroup = element.tag_name.eq_ignore_ascii_case("optgroup");
                if is_option {
                    let direct_option = document
                        .node(node_id)
                        .is_some_and(|option| option.parent() == Some(select_id));
                    if selectedness_is_dirty && direct_option {
                        set_selector_bit(&mut self.checked_options, node_id, false);
                        if selected_override == Some(node_id) {
                            set_selector_bit(&mut self.checked_options, node_id, true);
                        }
                    } else if has_selected_attribute(element) {
                        if let Some(previous) = last_selected {
                            set_selector_bit(&mut self.checked_options, previous, false);
                        }
                        last_selected = Some(node_id);
                    }
                    if first_enabled.is_none()
                        && !has_disabled_attribute(element)
                        && !disabled_optgroup
                    {
                        first_enabled = Some(node_id);
                    }
                    continue;
                }

                if element.tag_name.eq_ignore_ascii_case("select")
                    || element.tag_name.eq_ignore_ascii_case("hr")
                    || element.tag_name.eq_ignore_ascii_case("datalist")
                    || (is_optgroup && inside_optgroup)
                {
                    continue;
                }

                if let Some(first_child) = node.first_child() {
                    self.option_list_stack.push((
                        first_child,
                        inside_optgroup || is_optgroup,
                        disabled_optgroup || (is_optgroup && has_disabled_attribute(element)),
                    ));
                }
            }

            if selectedness_is_dirty {
                if let Some(options) = document.single_select_options(select_id) {
                    for option_id in options {
                        set_selector_bit(&mut self.checked_options, option_id, false);
                    }
                }
                if let Some(selected_override) = selected_override {
                    set_selector_bit(&mut self.checked_options, selected_override, true);
                }
            }

            if !selectedness_is_dirty
                && last_selected.is_none()
                && select_display_size_is_one(select)
            {
                if let Some(first_enabled) = first_enabled {
                    set_selector_bit(&mut self.checked_options, first_enabled, true);
                }
            }
        }

        self.checked_options_ready = true;
    }

    fn ensure_disabled_state(&mut self, document: &Document) {
        if self.disabled_state_ready {
            return;
        }

        let word_count = document.len().div_ceil(HOVERED_NODE_BITS);
        self.disabled_fieldset_ancestors.resize(word_count, 0);
        self.disabled_fieldset_ancestors.fill(0);
        self.nearest_disabled_select_ancestors.resize(word_count, 0);
        self.nearest_disabled_select_ancestors.fill(0);
        self.nearest_disabled_optgroup_ancestors
            .resize(word_count, 0);
        self.nearest_disabled_optgroup_ancestors.fill(0);
        self.disabled_state_stack.clear();
        for node_id in document.node_ids() {
            if document
                .node(node_id)
                .is_some_and(|node| node.parent().is_none())
            {
                self.disabled_state_stack.push(node_id);
            }
        }

        while let Some(parent_id) = self.disabled_state_stack.pop() {
            let Some(parent_node) = document.node(parent_id) else {
                continue;
            };
            let parent_fieldset_ancestor_disabled =
                selector_bit_is_set(&self.disabled_fieldset_ancestors, parent_id);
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
                            && (has_disabled_attribute(element)
                                || parent_fieldset_ancestor_disabled),
                        is_select,
                        is_select
                            && (has_disabled_attribute(element)
                                || parent_fieldset_ancestor_disabled),
                        is_optgroup,
                        is_optgroup && has_disabled_attribute(element),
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
                set_selector_bit(
                    &mut self.disabled_fieldset_ancestors,
                    child_id,
                    parent_fieldset_ancestor_disabled
                        || (parent_is_disabled_fieldset && !is_first_legend),
                );
                let child_select_ancestor_disabled = if parent_is_select {
                    parent_is_disabled_select
                } else {
                    selector_bit_is_set(&self.nearest_disabled_select_ancestors, parent_id)
                };
                set_selector_bit(
                    &mut self.nearest_disabled_select_ancestors,
                    child_id,
                    child_select_ancestor_disabled,
                );
                let child_optgroup_ancestor_disabled = if parent_is_optgroup {
                    parent_is_disabled_optgroup
                } else {
                    selector_bit_is_set(&self.nearest_disabled_optgroup_ancestors, parent_id)
                };
                set_selector_bit(
                    &mut self.nearest_disabled_optgroup_ancestors,
                    child_id,
                    child_optgroup_ancestor_disabled,
                );
                self.disabled_state_stack.push(child_id);
            }
        }
        self.disabled_state_ready = true;
    }

    fn is_target(&self, node_id: NodeId) -> bool {
        self.target_target == Some(node_id)
    }

    fn is_active(&mut self, document: &Document, node_id: NodeId) -> bool {
        if !self.active_elements_ready {
            self.active_elements.clear();
            if let Some(mut current) = self.active_target {
                self.active_elements
                    .resize(document.len().div_ceil(HOVERED_NODE_BITS), 0);
                self.active_elements.fill(0);
                while let Some(node) = document.node(current) {
                    if matches!(node.kind(), NodeKind::Element(_)) {
                        let index = current.index();
                        if let Some(bits) = self.active_elements.get_mut(index / HOVERED_NODE_BITS)
                        {
                            *bits |= 1_u64 << (index % HOVERED_NODE_BITS);
                        }
                    }
                    let Some(parent) = node.parent() else {
                        break;
                    };
                    current = parent;
                }
            }
            self.active_elements_ready = true;
        }
        self.active_elements
            .get(node_id.index() / HOVERED_NODE_BITS)
            .is_some_and(|bits| bits & (1_u64 << (node_id.index() % HOVERED_NODE_BITS)) != 0)
    }

    fn language_source(&mut self, document: &Document, node_id: NodeId) -> Option<NodeId> {
        if self.language_sources.len() != document.len() {
            self.language_sources.clear();
            self.language_sources.resize(document.len(), None);
            self.language_source_ready.clear();
            self.language_source_ready
                .resize(document.len().div_ceil(LANGUAGE_SOURCE_READY_BITS), 0);
        }

        let mut current = Some(node_id);
        let mut source = None;
        let mut boundary = None;
        let mut boundary_is_cached = false;
        while let Some(ancestor_id) = current {
            let index = ancestor_id.index();
            if self.language_source_is_ready(index) {
                source = self.language_sources[index];
                boundary = Some(ancestor_id);
                boundary_is_cached = true;
                break;
            }
            if document.node(ancestor_id).is_some_and(|node| {
                matches!(node.kind(), NodeKind::Element(element)
                    if element.attributes.iter().any(|attribute| attribute.name.eq_ignore_ascii_case("lang")))
            }) {
                source = Some(ancestor_id);
                boundary = Some(ancestor_id);
                break;
            }
            current = document.node(ancestor_id).and_then(|node| node.parent());
        }

        let mut current = Some(node_id);
        while let Some(ancestor_id) = current {
            if Some(ancestor_id) == boundary && boundary_is_cached {
                break;
            }
            let index = ancestor_id.index();
            if !self.language_source_is_ready(index) {
                self.language_sources[index] = source;
                self.mark_language_source_ready(index);
            }
            if Some(ancestor_id) == boundary {
                break;
            }
            current = document.node(ancestor_id).and_then(|node| node.parent());
        }
        source
    }

    fn language_source_is_ready(&self, node_index: usize) -> bool {
        self.language_source_ready
            .get(node_index / LANGUAGE_SOURCE_READY_BITS)
            .is_some_and(|bits| bits & (1_u64 << (node_index % LANGUAGE_SOURCE_READY_BITS)) != 0)
    }

    fn mark_language_source_ready(&mut self, node_index: usize) {
        if let Some(bits) = self
            .language_source_ready
            .get_mut(node_index / LANGUAGE_SOURCE_READY_BITS)
        {
            *bits |= 1_u64 << (node_index % LANGUAGE_SOURCE_READY_BITS);
        }
    }

    fn matches_language(&mut self, document: &Document, node_id: NodeId, expected: &str) -> bool {
        let Some(source_id) = self.language_source(document, node_id) else {
            return false;
        };
        let Some(NodeKind::Element(element)) = document.node(source_id).map(|node| node.kind())
        else {
            return false;
        };
        let Some(language) = element
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case("lang"))
            .map(|attribute| attribute.value.as_ref())
        else {
            return false;
        };
        !language.is_empty()
            && (language.eq_ignore_ascii_case(expected)
                || language.get(..expected.len()).is_some_and(|prefix| {
                    prefix.eq_ignore_ascii_case(expected)
                        && language.as_bytes().get(expected.len()) == Some(&b'-')
                }))
    }

    fn previous_element_sibling(&mut self, document: &Document, node_id: NodeId) -> Option<NodeId> {
        if !self.previous_element_siblings_ready {
            self.previous_element_siblings.clear();
            self.previous_element_siblings.resize(document.len(), None);
            for parent_id in document.node_ids() {
                let mut previous_element = None;
                for child_id in document.children(parent_id) {
                    if matches!(
                        document.node(child_id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    ) {
                        self.previous_element_siblings[child_id.index()] = previous_element;
                        previous_element = Some(child_id);
                    }
                }
            }
            self.previous_element_siblings_ready = true;
        }
        self.previous_element_siblings
            .get(node_id.index())
            .copied()
            .flatten()
    }

    fn is_last_element_child(&mut self, document: &Document, node_id: NodeId) -> bool {
        if !self.last_element_children_ready {
            self.last_element_children.clear();
            self.last_element_children
                .resize(document.len().div_ceil(64), 0);
            for parent_id in document.node_ids() {
                let mut last_element_child = None;
                for child_id in document.children(parent_id) {
                    if matches!(
                        document.node(child_id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    ) {
                        last_element_child = Some(child_id);
                    }
                }
                if let Some(child_id) = last_element_child {
                    self.last_element_children[child_id.index() / 64] |=
                        1_u64 << (child_id.index() % 64);
                }
            }
            self.last_element_children_ready = true;
        }
        self.last_element_children
            .get(node_id.index() / 64)
            .is_some_and(|word| word & (1_u64 << (node_id.index() % 64)) != 0)
    }

    fn is_only_element_child(&mut self, document: &Document, node_id: NodeId) -> bool {
        document
            .node(node_id)
            .and_then(|node| node.parent())
            .and_then(|parent_id| document.node(parent_id))
            .is_some_and(|parent| matches!(parent.kind(), NodeKind::Element(_)))
            && self.previous_element_sibling(document, node_id).is_none()
            && self.is_last_element_child(document, node_id)
    }

    fn nth_child_matches(
        &mut self,
        document: &Document,
        node_id: NodeId,
        nth_child: NthChild,
    ) -> bool {
        self.element_child_position(document, node_id)
            .is_some_and(|position| nth_child.matches_position(position))
    }

    fn nth_last_child_matches(
        &mut self,
        document: &Document,
        node_id: NodeId,
        nth_child: NthChild,
    ) -> bool {
        self.element_child_position_from_end(document, node_id)
            .is_some_and(|position| nth_child.matches_position(position))
    }

    fn element_child_position(&mut self, document: &Document, node_id: NodeId) -> Option<u16> {
        if !self.element_child_positions_ready {
            self.element_child_positions.clear();
            self.element_child_positions.resize(document.len(), 0);
            for parent_id in document.node_ids() {
                let mut position = 0_u16;
                for child_id in document.children(parent_id) {
                    if matches!(
                        document.node(child_id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    ) {
                        position = position.saturating_add(1);
                        self.element_child_positions[child_id.index()] = position;
                    }
                }
            }
            self.element_child_positions_ready = true;
        }
        self.element_child_positions
            .get(node_id.index())
            .copied()
            .filter(|position| *position != 0)
    }

    fn element_child_position_from_end(
        &mut self,
        document: &Document,
        node_id: NodeId,
    ) -> Option<u16> {
        if !self.element_child_positions_from_end_ready {
            self.element_child_positions_from_end.clear();
            self.element_child_positions_from_end
                .resize(document.len(), 0);
            for parent_id in document.node_ids() {
                let mut remaining = 0_u16;
                for child_id in document.children(parent_id) {
                    if matches!(
                        document.node(child_id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    ) {
                        remaining = remaining.saturating_add(1);
                    }
                }
                for child_id in document.children(parent_id) {
                    if matches!(
                        document.node(child_id).map(|node| node.kind()),
                        Some(NodeKind::Element(_))
                    ) {
                        self.element_child_positions_from_end[child_id.index()] = remaining;
                        remaining = remaining.saturating_sub(1);
                    }
                }
            }
            self.element_child_positions_from_end_ready = true;
        }
        self.element_child_positions_from_end
            .get(node_id.index())
            .copied()
            .filter(|position| *position != 0)
    }

    fn element_type_position(&mut self, document: &Document, node_id: NodeId) -> Option<u16> {
        if !self.element_type_positions_ready {
            self.element_type_positions.clear();
            self.element_type_positions.resize(document.len(), 0);
            let mut counts = HashMap::<AsciiInsensitiveTagName<'_>, u16>::new();
            for parent_id in document.node_ids() {
                counts.clear();
                for child_id in document.children(parent_id) {
                    let Some(NodeKind::Element(element)) =
                        document.node(child_id).map(|node| node.kind())
                    else {
                        continue;
                    };
                    let position = counts
                        .entry(AsciiInsensitiveTagName(&element.tag_name))
                        .or_default();
                    *position = position.saturating_add(1);
                    self.element_type_positions[child_id.index()] = *position;
                }
            }
            self.element_type_positions_ready = true;
        }
        self.element_type_positions
            .get(node_id.index())
            .copied()
            .filter(|position| *position != 0)
    }

    fn element_type_position_from_end(
        &mut self,
        document: &Document,
        node_id: NodeId,
    ) -> Option<u16> {
        if !self.element_type_positions_from_end_ready {
            self.element_type_positions_from_end.clear();
            self.element_type_positions_from_end
                .resize(document.len(), 0);
            let mut counts = HashMap::<AsciiInsensitiveTagName<'_>, u16>::new();
            for parent_id in document.node_ids() {
                counts.clear();
                for child_id in document.children(parent_id) {
                    let Some(NodeKind::Element(element)) =
                        document.node(child_id).map(|node| node.kind())
                    else {
                        continue;
                    };
                    let count = counts
                        .entry(AsciiInsensitiveTagName(&element.tag_name))
                        .or_default();
                    *count = count.saturating_add(1);
                }
                for child_id in document.children(parent_id) {
                    let Some(NodeKind::Element(element)) =
                        document.node(child_id).map(|node| node.kind())
                    else {
                        continue;
                    };
                    let Some(remaining) =
                        counts.get_mut(&AsciiInsensitiveTagName(&element.tag_name))
                    else {
                        continue;
                    };
                    self.element_type_positions_from_end[child_id.index()] = *remaining;
                    *remaining = remaining.saturating_sub(1);
                }
            }
            self.element_type_positions_from_end_ready = true;
        }
        self.element_type_positions_from_end
            .get(node_id.index())
            .copied()
            .filter(|position| *position != 0)
    }

    fn of_type_matches(
        &mut self,
        document: &Document,
        node_id: NodeId,
        selector: OfTypeSelector,
    ) -> bool {
        match selector {
            OfTypeSelector::First => self.element_type_position(document, node_id) == Some(1),
            OfTypeSelector::Last => {
                self.element_type_position_from_end(document, node_id) == Some(1)
            }
            OfTypeSelector::Only => {
                self.element_type_position(document, node_id) == Some(1)
                    && self.element_type_position_from_end(document, node_id) == Some(1)
            }
            OfTypeSelector::Nth(formula) => self
                .element_type_position(document, node_id)
                .is_some_and(|position| formula.matches_position(position)),
            OfTypeSelector::NthLast(formula) => self
                .element_type_position_from_end(document, node_id)
                .is_some_and(|position| formula.matches_position(position)),
        }
    }
}

#[derive(Clone, Copy)]
struct BoundedLanguageTag<'a> {
    primary: &'a str,
    script: Option<&'a str>,
}

fn parse_bounded_language_tag(language: &str) -> Option<BoundedLanguageTag<'_>> {
    if language.is_empty() || language.len() > 64 || !language.is_ascii() {
        return None;
    }
    let mut subtags = language.split('-');
    let primary = subtags.next()?;
    if !(2..=8).contains(&primary.len()) || !primary.bytes().all(|byte| byte.is_ascii_alphabetic())
    {
        return None;
    }

    let mut script = None;
    let mut region_seen = false;
    let mut variant_seen = false;
    let mut first_variant_start = None;
    let mut extlang_count = 0;
    let mut in_extension = false;
    let mut private_use = false;
    let mut extension_needs_subtag = false;
    let mut extension_singletons = 0u64;
    let singleton_bit = |subtag: &str| {
        let byte = subtag.as_bytes()[0].to_ascii_lowercase();
        let bit = if byte.is_ascii_digit() {
            byte - b'0'
        } else {
            byte - b'a' + 10
        };
        1u64 << bit
    };
    let mut next_subtag_start = primary.len() + 1;
    for subtag in subtags {
        let current_subtag_start = next_subtag_start;
        next_subtag_start += subtag.len() + 1;
        if subtag.is_empty()
            || subtag.len() > 8
            || !subtag.bytes().all(|byte| byte.is_ascii_alphanumeric())
        {
            return None;
        }
        if private_use {
            extension_needs_subtag = false;
            continue;
        }
        if in_extension {
            if extension_needs_subtag {
                if subtag.len() < 2 {
                    return None;
                }
                extension_needs_subtag = false;
            } else if subtag.len() == 1 {
                let bit = singleton_bit(subtag);
                if extension_singletons & bit != 0 {
                    return None;
                }
                extension_singletons |= bit;
                extension_needs_subtag = true;
                private_use = subtag.eq_ignore_ascii_case("x");
            }
            continue;
        }
        if subtag.len() == 1 {
            let bit = singleton_bit(subtag);
            if extension_singletons & bit != 0 {
                return None;
            }
            extension_singletons |= bit;
            in_extension = true;
            extension_needs_subtag = true;
            private_use = subtag.eq_ignore_ascii_case("x");
            continue;
        }
        if subtag.len() == 4 && subtag.bytes().all(|byte| byte.is_ascii_alphabetic()) {
            if script.is_some() || region_seen || variant_seen {
                return None;
            }
            script = Some(subtag);
        } else if (subtag.len() == 2 && subtag.bytes().all(|byte| byte.is_ascii_alphabetic()))
            || (subtag.len() == 3 && subtag.bytes().all(|byte| byte.is_ascii_digit()))
        {
            if region_seen || variant_seen {
                return None;
            }
            region_seen = true;
        } else if (5..=8).contains(&subtag.len())
            || (subtag.len() == 4 && subtag.as_bytes()[0].is_ascii_digit())
        {
            if let Some(start) = first_variant_start {
                if language[start..current_subtag_start]
                    .split('-')
                    .any(|previous| previous.eq_ignore_ascii_case(subtag))
                {
                    return None;
                }
            } else {
                first_variant_start = Some(current_subtag_start);
            }
            variant_seen = true;
        } else if primary.len() <= 3
            && extlang_count < 3
            && script.is_none()
            && !region_seen
            && !variant_seen
            && subtag.len() == 3
            && subtag.bytes().all(|byte| byte.is_ascii_alphabetic())
        {
            extlang_count += 1;
        } else {
            return None;
        }
    }
    if extension_needs_subtag {
        return None;
    }

    Some(BoundedLanguageTag { primary, script })
}

pub(super) fn has_cjk_line_break_writing_system(language: &str) -> bool {
    let Some(BoundedLanguageTag { primary, script }) = parse_bounded_language_tag(language) else {
        return false;
    };
    match script {
        Some(script) => {
            script.eq_ignore_ascii_case("Hant")
                || script.eq_ignore_ascii_case("Hans")
                || script.eq_ignore_ascii_case("Hani")
                || script.eq_ignore_ascii_case("Hanb")
                || script.eq_ignore_ascii_case("Bopo")
                || script.eq_ignore_ascii_case("Jpan")
                || script.eq_ignore_ascii_case("Hrkt")
                || script.eq_ignore_ascii_case("Hira")
                || script.eq_ignore_ascii_case("Kana")
        }
        None => primary.eq_ignore_ascii_case("zh") || primary.eq_ignore_ascii_case("ja"),
    }
}

pub(super) fn has_turkic_case_mapping(language: &str) -> bool {
    let Some(BoundedLanguageTag { primary, script }) = parse_bounded_language_tag(language) else {
        return false;
    };
    (primary.eq_ignore_ascii_case("tr") || primary.eq_ignore_ascii_case("az"))
        && script.is_none_or(|script| script.eq_ignore_ascii_case("Latn"))
}

#[derive(Clone, Debug)]
pub(super) struct Rule {
    pub(super) selectors: Vec<Selector>,
    pub(super) declarations: Vec<Declaration>,
    pub(super) source_order: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Declaration {
    pub(super) property: Property,
    pub(super) important: bool,
}

impl Selector {
    pub(super) fn specificity(&self) -> Specificity {
        self.specificity
    }

    pub(super) fn target(&self) -> SelectorTarget {
        self.target
    }

    pub(super) fn matches(
        &self,
        document: &Document,
        node_id: NodeId,
        scratch: &mut SelectorMatchScratch,
    ) -> bool {
        let Some(last_compound) = self.compounds.len().checked_sub(1) else {
            return false;
        };
        if self.combinators.last() == Some(&Combinator::GeneralSibling) {
            let Some(slot) = self.general_sibling_slot else {
                return false;
            };
            let Some(NodeKind::Element(element)) = document.node(node_id).map(|node| node.kind())
            else {
                return false;
            };
            return self.compounds[last_compound]
                .matches_element_at(document, node_id, element, scratch)
                && scratch.has_previous_general_sibling(document, node_id, slot);
        }
        self.matches_through(document, node_id, last_compound, scratch)
    }

    fn matches_general_sibling_prefix(
        &self,
        document: &Document,
        node_id: NodeId,
        scratch: &mut SelectorMatchScratch,
    ) -> bool {
        let Some(prefix_last_compound) = self.compounds.len().checked_sub(2) else {
            return false;
        };
        self.matches_through(document, node_id, prefix_last_compound, scratch)
    }

    fn matches_through(
        &self,
        document: &Document,
        node_id: NodeId,
        last_compound: usize,
        scratch: &mut SelectorMatchScratch,
    ) -> bool {
        let Some(NodeKind::Element(element)) = document.node(node_id).map(|node| node.kind())
        else {
            return false;
        };
        if !self.compounds[last_compound].matches_element_at(document, node_id, element, scratch) {
            return false;
        }
        if last_compound == 0 {
            return true;
        }
        if self.combinators.get(last_compound - 1) == Some(&Combinator::AdjacentSibling) {
            let Some(previous_sibling) = scratch.previous_element_sibling(document, node_id) else {
                return false;
            };
            let prefix_last_compound = last_compound - 1;
            let Some(NodeKind::Element(element)) =
                document.node(previous_sibling).map(|node| node.kind())
            else {
                return false;
            };
            if !self.compounds[prefix_last_compound].matches_element_at(
                document,
                previous_sibling,
                element,
                scratch,
            ) {
                return false;
            }
            if prefix_last_compound == 0 {
                return true;
            }
            return self.matches_ancestor_chain(
                document,
                previous_sibling,
                prefix_last_compound + 1,
                scratch,
            );
        }
        self.matches_ancestor_chain(document, node_id, last_compound + 1, scratch)
    }

    #[inline(always)]
    fn matches_ancestor_chain(
        &self,
        document: &Document,
        node_id: NodeId,
        compound_count: usize,
        scratch: &mut SelectorMatchScratch,
    ) -> bool {
        scratch.ancestors.clear();
        let mut current = Some(node_id);
        while let Some(ancestor_id) = current {
            let Some(node) = document.node(ancestor_id) else {
                return false;
            };
            if matches!(node.kind(), NodeKind::Element(_)) {
                scratch.ancestors.push(ancestor_id);
            }
            current = node.parent();
        }
        if scratch.ancestors.first() != Some(&node_id) {
            return false;
        }

        scratch.cumulative.resize(compound_count, false);
        scratch.previous.resize(compound_count, false);
        scratch.current.resize(compound_count, false);
        scratch.cumulative.fill(false);
        scratch.previous.fill(false);
        scratch.current.fill(false);

        for ancestor_index in (0..scratch.ancestors.len()).rev() {
            let ancestor_id = scratch.ancestors[ancestor_index];
            let Some(NodeKind::Element(element)) =
                document.node(ancestor_id).map(|node| node.kind())
            else {
                continue;
            };
            for compound_index in 0..compound_count {
                if !self.compounds[compound_index].matches_element_at(
                    document,
                    ancestor_id,
                    element,
                    scratch,
                ) {
                    scratch.current[compound_index] = false;
                    continue;
                }
                scratch.current[compound_index] = if compound_index == 0 {
                    true
                } else {
                    match self.combinators[compound_index - 1] {
                        Combinator::Child => scratch.previous[compound_index - 1],
                        Combinator::Descendant => scratch.cumulative[compound_index - 1],
                        Combinator::AdjacentSibling | Combinator::GeneralSibling => false,
                    }
                };
            }
            for compound_index in 0..compound_count {
                scratch.cumulative[compound_index] |= scratch.current[compound_index];
            }
            std::mem::swap(&mut scratch.previous, &mut scratch.current);
        }

        scratch.previous[compound_count - 1]
    }

    #[cfg(test)]
    fn matches_rightmost(&self, element: &ElementData) -> bool {
        self.compounds
            .last()
            .is_some_and(|compound| compound.matches_element(element))
    }

    fn index_key(&self) -> SelectorIndexKey<'_> {
        let Some(compound) = self.compounds.last() else {
            return SelectorIndexKey::Universal;
        };
        compound.index_key()
    }
}

impl CompoundSelector {
    fn index_key(&self) -> SelectorIndexKey<'_> {
        if let Some(id) = self.ids.first() {
            SelectorIndexKey::Id(id)
        } else if let Some(class) = self.classes.first() {
            SelectorIndexKey::Class(class)
        } else if let Some(tag) = self.tag_name.as_ref() {
            SelectorIndexKey::Tag(tag)
        } else {
            SelectorIndexKey::Universal
        }
    }

    fn specificity(&self) -> Specificity {
        let mut specificity = Specificity(
            u16::try_from(self.ids.len()).unwrap_or(u16::MAX),
            u16::try_from(self.classes.len())
                .unwrap_or(u16::MAX)
                .saturating_add(self.first_child_count)
                .saturating_add(self.last_child_count)
                .saturating_add(self.only_child_count)
                .saturating_add(self.root_count)
                .saturating_add(self.empty_count)
                .saturating_add(self.hover_count)
                .saturating_add(self.focus_count)
                .saturating_add(self.focus_visible_count)
                .saturating_add(self.focus_within_count)
                .saturating_add(self.active_count)
                .saturating_add(self.target_count)
                .saturating_add(self.link_count)
                .saturating_add(self.visited_count)
                .saturating_add(self.enabled_count)
                .saturating_add(self.disabled_count)
                .saturating_add(self.checked_count)
                .saturating_add(self.indeterminate_count)
                .saturating_add(self.required_count)
                .saturating_add(self.optional_count)
                .saturating_add(self.placeholder_shown_count)
                .saturating_add(self.read_only_count)
                .saturating_add(self.read_write_count)
                .saturating_add(u16::try_from(self.nth_children.len()).unwrap_or(u16::MAX))
                .saturating_add(u16::try_from(self.nth_last_children.len()).unwrap_or(u16::MAX))
                .saturating_add(u16::try_from(self.of_type_selectors.len()).unwrap_or(u16::MAX))
                .saturating_add(u16::try_from(self.language_tags.len()).unwrap_or(u16::MAX))
                .saturating_add(u16::try_from(self.attribute_selectors.len()).unwrap_or(u16::MAX)),
            u16::from(self.tag_name.is_some()),
        );
        for argument in &self.not_selectors {
            let argument_specificity = argument.specificity();
            specificity.0 = specificity.0.saturating_add(argument_specificity.0);
            specificity.1 = specificity.1.saturating_add(argument_specificity.1);
            specificity.2 = specificity.2.saturating_add(argument_specificity.2);
        }
        specificity
    }

    fn simple_selector_count(&self) -> usize {
        usize::from(self.tag_name.is_some())
            .saturating_add(usize::from(self.universal))
            .saturating_add(self.ids.len())
            .saturating_add(self.classes.len())
            .saturating_add(usize::from(self.first_child_count))
            .saturating_add(usize::from(self.last_child_count))
            .saturating_add(usize::from(self.only_child_count))
            .saturating_add(usize::from(self.root_count))
            .saturating_add(usize::from(self.empty_count))
            .saturating_add(usize::from(self.hover_count))
            .saturating_add(usize::from(self.focus_count))
            .saturating_add(usize::from(self.focus_visible_count))
            .saturating_add(usize::from(self.focus_within_count))
            .saturating_add(usize::from(self.active_count))
            .saturating_add(usize::from(self.target_count))
            .saturating_add(usize::from(self.link_count))
            .saturating_add(usize::from(self.visited_count))
            .saturating_add(usize::from(self.enabled_count))
            .saturating_add(usize::from(self.disabled_count))
            .saturating_add(usize::from(self.checked_count))
            .saturating_add(usize::from(self.indeterminate_count))
            .saturating_add(usize::from(self.required_count))
            .saturating_add(usize::from(self.optional_count))
            .saturating_add(usize::from(self.placeholder_shown_count))
            .saturating_add(usize::from(self.read_only_count))
            .saturating_add(usize::from(self.read_write_count))
            .saturating_add(self.nth_children.len())
            .saturating_add(self.nth_last_children.len())
            .saturating_add(self.of_type_selectors.len())
            .saturating_add(self.language_tags.len())
            .saturating_add(self.attribute_selectors.len())
    }

    fn matches_element(&self, element: &ElementData) -> bool {
        if self
            .tag_name
            .as_deref()
            .is_some_and(|tag| !element.tag_name.eq_ignore_ascii_case(tag))
        {
            return false;
        }

        self.ids.iter().all(|id| {
            element.attributes.iter().any(|attribute| {
                attribute.name.as_ref() == "id" && attribute.value.as_ref() == id.as_ref()
            })
        }) && self.classes.iter().all(|class| {
            element.attributes.iter().any(|attribute| {
                attribute.name.as_ref() == "class"
                    && attribute
                        .value
                        .split_ascii_whitespace()
                        .any(|token| token == &**class)
            })
        }) && self.attribute_selectors.iter().all(|selector| {
            element
                .attributes
                .iter()
                .any(|attribute| selector.matches(attribute))
        })
    }

    fn matches_element_at(
        &self,
        document: &Document,
        node_id: NodeId,
        element: &ElementData,
        scratch: &mut SelectorMatchScratch,
    ) -> bool {
        if !self.matches_element(element) {
            return false;
        }
        let user_editable_text_input = (self.read_only_count > 0 || self.read_write_count > 0)
            && is_user_editable_text_input(document, node_id, element, scratch);
        (self.first_child_count == 0
            || scratch
                .previous_element_sibling(document, node_id)
                .is_none())
            && (self.last_child_count == 0 || scratch.is_last_element_child(document, node_id))
            && (self.only_child_count == 0 || scratch.is_only_element_child(document, node_id))
            && (self.root_count == 0 || is_document_element(document, node_id))
            && (self.hover_count == 0 || scratch.is_hovered(node_id))
            && (self.focus_count == 0 || scratch.is_focused(node_id))
            && (self.focus_visible_count == 0 || scratch.is_focus_visible(node_id))
            && (self.focus_within_count == 0 || scratch.is_focus_within(document, node_id))
            && (self.active_count == 0 || scratch.is_active(document, node_id))
            && (self.target_count == 0 || scratch.is_target(node_id))
            && (self.link_count == 0 || is_unvisited_link(element))
            && self.visited_count == 0
            && (self.enabled_count == 0
                || scratch.matches_enabled_state(document, node_id, element, true))
            && (self.disabled_count == 0
                || scratch.matches_enabled_state(document, node_id, element, false))
            && (self.checked_count == 0
                || scratch.matches_checked_state(document, node_id, element))
            && (self.indeterminate_count == 0
                || scratch.matches_indeterminate_state(document, node_id, element))
            && (self.required_count == 0 || is_required_control(element))
            && (self.optional_count == 0 || is_optional_control(element))
            && (self.placeholder_shown_count == 0
                || document
                    .text_control_render_value_or_placeholder_cow(node_id, 0)
                    .is_some_and(|(_, placeholder_shown)| placeholder_shown))
            && (self.read_only_count == 0 || !user_editable_text_input)
            && (self.read_write_count == 0 || user_editable_text_input)
            && (self.empty_count == 0
                || !document.children(node_id).any(|child_id| {
                    document
                        .node(child_id)
                        .is_some_and(|node| match node.kind() {
                            NodeKind::Element(_) => true,
                            NodeKind::Text(text) => !text.is_empty(),
                            NodeKind::Document => false,
                        })
                }))
            && self
                .nth_children
                .iter()
                .all(|&nth_child| scratch.nth_child_matches(document, node_id, nth_child))
            && self
                .nth_last_children
                .iter()
                .all(|&nth_child| scratch.nth_last_child_matches(document, node_id, nth_child))
            && self
                .of_type_selectors
                .iter()
                .all(|&selector| scratch.of_type_matches(document, node_id, selector))
            && self
                .language_tags
                .iter()
                .all(|language| scratch.matches_language(document, node_id, language))
            && self
                .not_selectors
                .iter()
                .all(|selector| !selector.matches(document, node_id, element, scratch))
    }
}

fn is_unvisited_link(element: &ElementData) -> bool {
    element.tag_name.eq_ignore_ascii_case("a")
        && element
            .attributes
            .iter()
            .any(|attribute| attribute.name.eq_ignore_ascii_case("href"))
}

fn has_input_type(element: &ElementData, expected: &str) -> bool {
    element.tag_name.eq_ignore_ascii_case("input")
        && element
            .attributes
            .iter()
            .find(|attribute| attribute.name.eq_ignore_ascii_case("type"))
            .is_some_and(|attribute| attribute.value.eq_ignore_ascii_case(expected))
}

fn is_required_control(element: &ElementData) -> bool {
    has_required_attribute(element) && element.required_attribute_applies()
}

fn is_optional_control(element: &ElementData) -> bool {
    element.required_attribute_applies() && !has_required_attribute(element)
}

fn is_user_editable_text_input(
    document: &Document,
    node_id: NodeId,
    element: &ElementData,
    scratch: &mut SelectorMatchScratch,
) -> bool {
    document.text_control_is_read_only(node_id) == Some(false)
        && scratch.matches_enabled_state(document, node_id, element, true)
}

fn has_required_attribute(element: &ElementData) -> bool {
    element
        .attributes
        .iter()
        .any(|attribute| attribute.name.eq_ignore_ascii_case("required"))
}

fn is_enableable_element(element: &ElementData) -> bool {
    [
        "button", "input", "select", "textarea", "fieldset", "option", "optgroup",
    ]
    .iter()
    .any(|tag| element.tag_name.eq_ignore_ascii_case(tag))
}

fn has_selected_attribute(element: &ElementData) -> bool {
    element
        .attributes
        .iter()
        .any(|attribute| attribute.name.eq_ignore_ascii_case("selected"))
}

fn has_multiple_attribute(element: &ElementData) -> bool {
    element
        .attributes
        .iter()
        .any(|attribute| attribute.name.eq_ignore_ascii_case("multiple"))
}

fn select_display_size_is_one(element: &ElementData) -> bool {
    let Some(size) = element
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case("size"))
    else {
        return true;
    };
    parse_nonnegative_integer_is_one(&size.value).unwrap_or(true)
}

fn parse_nonnegative_integer_is_one(source: &str) -> Option<bool> {
    let bytes = source.as_bytes();
    let mut position = 0;
    while bytes
        .get(position)
        .copied()
        .is_some_and(is_css_whitespace_byte)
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
    let digit_start = position;
    let mut value = 0_u8;
    while let Some(digit @ b'0'..=b'9') = bytes.get(position).copied() {
        value = value.saturating_mul(10).saturating_add(digit - b'0').min(2);
        position += 1;
    }
    if position == digit_start || (negative && value != 0) {
        return None;
    }
    Some(value == 1)
}

fn has_disabled_attribute(element: &ElementData) -> bool {
    element
        .attributes
        .iter()
        .any(|attribute| attribute.name.eq_ignore_ascii_case("disabled"))
}

fn selector_bit_is_set(bits: &[u64], node_id: NodeId) -> bool {
    bits.get(node_id.index() / HOVERED_NODE_BITS)
        .is_some_and(|word| word & (1_u64 << (node_id.index() % HOVERED_NODE_BITS)) != 0)
}

fn set_selector_bit(bits: &mut [u64], node_id: NodeId, value: bool) {
    let Some(word) = bits.get_mut(node_id.index() / HOVERED_NODE_BITS) else {
        return;
    };
    let mask = 1_u64 << (node_id.index() % HOVERED_NODE_BITS);
    if value {
        *word |= mask;
    } else {
        *word &= !mask;
    }
}

fn is_document_element(document: &Document, node_id: NodeId) -> bool {
    let Some(parent_id) = document.node(node_id).and_then(|node| node.parent()) else {
        return false;
    };
    if !document
        .node(parent_id)
        .is_some_and(|parent| matches!(parent.kind(), NodeKind::Document))
    {
        return false;
    }

    document.children(parent_id).find(|child_id| {
        matches!(
            document.node(*child_id).map(|node| node.kind()),
            Some(NodeKind::Element(_))
        )
    }) == Some(node_id)
}

impl SimpleSelector {
    fn specificity(&self) -> Specificity {
        match self {
            Self::Type(_) => Specificity(0, 0, 1),
            Self::Id(_) => Specificity(1, 0, 0),
            Self::Class(_)
            | Self::Attribute(_)
            | Self::FirstChild
            | Self::LastChild
            | Self::OnlyChild
            | Self::Root
            | Self::Empty
            | Self::NthChild(_)
            | Self::NthLastChild(_)
            | Self::OfType(_)
            | Self::Lang(_)
            | Self::Hover
            | Self::Focus
            | Self::FocusVisible
            | Self::FocusWithin
            | Self::Active
            | Self::Target
            | Self::Link
            | Self::Visited
            | Self::Enabled
            | Self::Disabled
            | Self::Checked
            | Self::Indeterminate
            | Self::Required
            | Self::Optional
            | Self::PlaceholderShown
            | Self::ReadOnly
            | Self::ReadWrite => Specificity(0, 1, 0),
            Self::Universal => Specificity::default(),
        }
    }

    fn matches(
        &self,
        document: &Document,
        node_id: NodeId,
        element: &ElementData,
        scratch: &mut SelectorMatchScratch,
    ) -> bool {
        match self {
            Self::Type(tag_name) => element.tag_name.eq_ignore_ascii_case(tag_name),
            Self::Universal => true,
            Self::Id(id) => element.attributes.iter().any(|attribute| {
                attribute.name.as_ref() == "id" && attribute.value.as_ref() == id.as_ref()
            }),
            Self::Class(class) => element.attributes.iter().any(|attribute| {
                attribute.name.as_ref() == "class"
                    && attribute
                        .value
                        .split_ascii_whitespace()
                        .any(|token| token == &**class)
            }),
            Self::Attribute(selector) => element
                .attributes
                .iter()
                .any(|attribute| selector.matches(attribute)),
            Self::FirstChild => scratch
                .previous_element_sibling(document, node_id)
                .is_none(),
            Self::LastChild => scratch.is_last_element_child(document, node_id),
            Self::OnlyChild => scratch.is_only_element_child(document, node_id),
            Self::Root => is_document_element(document, node_id),
            Self::Empty => !document.children(node_id).any(|child_id| {
                document
                    .node(child_id)
                    .is_some_and(|node| match node.kind() {
                        NodeKind::Element(_) => true,
                        NodeKind::Text(text) => !text.is_empty(),
                        NodeKind::Document => false,
                    })
            }),
            Self::NthChild(nth_child) => scratch.nth_child_matches(document, node_id, *nth_child),
            Self::NthLastChild(nth_child) => {
                scratch.nth_last_child_matches(document, node_id, *nth_child)
            }
            Self::OfType(selector) => scratch.of_type_matches(document, node_id, *selector),
            Self::Lang(language) => scratch.matches_language(document, node_id, language),
            Self::Hover => scratch.is_hovered(node_id),
            Self::Focus => scratch.is_focused(node_id),
            Self::FocusVisible => scratch.is_focus_visible(node_id),
            Self::FocusWithin => scratch.is_focus_within(document, node_id),
            Self::Active => scratch.is_active(document, node_id),
            Self::Target => scratch.is_target(node_id),
            Self::Link => is_unvisited_link(element),
            Self::Visited => false,
            Self::Enabled => scratch.matches_enabled_state(document, node_id, element, true),
            Self::Disabled => scratch.matches_enabled_state(document, node_id, element, false),
            Self::Checked => scratch.matches_checked_state(document, node_id, element),
            Self::Indeterminate => scratch.matches_indeterminate_state(document, node_id, element),
            Self::Required => is_required_control(element),
            Self::Optional => is_optional_control(element),
            Self::PlaceholderShown => document
                .text_control_render_value_or_placeholder_cow(node_id, 0)
                .is_some_and(|(_, placeholder_shown)| placeholder_shown),
            Self::ReadOnly => !is_user_editable_text_input(document, node_id, element, scratch),
            Self::ReadWrite => is_user_editable_text_input(document, node_id, element, scratch),
        }
    }
}

enum SelectorIndexKey<'a> {
    Id(&'a str),
    Class(&'a str),
    Tag(&'a str),
    Universal,
}

/// Per-computation buckets. Each selector is indexed once; the index is discarded with the
/// style pass and never retained as document or global state.
pub(super) struct RuleIndex<'rules> {
    by_id: HashMap<&'rules str, Vec<usize>>,
    by_class: HashMap<&'rules str, Vec<usize>>,
    by_tag: HashMap<&'rules str, Vec<usize>>,
    universal: Vec<usize>,
    rule_count: usize,
}

impl<'rules> RuleIndex<'rules> {
    pub(super) fn new(rules: &'rules [Rule]) -> Self {
        let mut index = Self {
            by_id: HashMap::new(),
            by_class: HashMap::new(),
            by_tag: HashMap::new(),
            universal: Vec::new(),
            rule_count: rules.len(),
        };
        for (rule_index, rule) in rules.iter().enumerate() {
            for selector in &rule.selectors {
                match selector.index_key() {
                    SelectorIndexKey::Id(id) => push_index(&mut index.by_id, id, rule_index),
                    SelectorIndexKey::Class(class) => {
                        push_index(&mut index.by_class, class, rule_index);
                    }
                    SelectorIndexKey::Tag(tag) => push_index(&mut index.by_tag, tag, rule_index),
                    SelectorIndexKey::Universal => index.universal.push(rule_index),
                }
            }
        }
        index
    }

    pub(super) fn is_selective(&self) -> bool {
        let largest_bucket = self
            .universal
            .len()
            .max(self.by_id.values().map(Vec::len).max().unwrap_or(0))
            .max(self.by_class.values().map(Vec::len).max().unwrap_or(0))
            .max(self.by_tag.values().map(Vec::len).max().unwrap_or(0));
        largest_bucket.saturating_mul(2) < self.rule_count
    }

    pub(super) fn candidate_rules(
        &self,
        element: &acro_dom::ElementData,
        output: &mut Vec<usize>,
    ) -> bool {
        output.clear();
        if !self.append_candidates(&self.universal, output) {
            output.clear();
            return false;
        }
        if let Some(rules) = self.by_tag.get(element.tag_name.as_ref()) {
            if !self.append_candidates(rules, output) {
                output.clear();
                return false;
            }
        } else {
            for (tag_name, rules) in &self.by_tag {
                if element.tag_name.eq_ignore_ascii_case(tag_name)
                    && !self.append_candidates(rules, output)
                {
                    output.clear();
                    return false;
                }
            }
        }
        for attribute in &element.attributes {
            match &*attribute.name {
                "id" => {
                    if let Some(rules) = self.by_id.get(attribute.value.as_ref()) {
                        if !self.append_candidates(rules, output) {
                            output.clear();
                            return false;
                        }
                    }
                }
                "class" => {
                    for class in attribute.value.split_ascii_whitespace() {
                        if let Some(rules) = self.by_class.get(class) {
                            if !self.append_candidates(rules, output) {
                                output.clear();
                                return false;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        output.sort_unstable();
        output.dedup();
        if self.is_dense(output) {
            output.clear();
            return false;
        }
        true
    }

    fn is_dense(&self, rule_ids: &[usize]) -> bool {
        rule_ids.len().saturating_mul(2) >= self.rule_count
    }

    fn append_candidates(&self, bucket: &[usize], output: &mut Vec<usize>) -> bool {
        let candidate_count = output.len().saturating_add(bucket.len());
        if candidate_count.saturating_mul(2) >= self.rule_count {
            output.extend(bucket.iter().copied());
            output.sort_unstable();
            output.dedup();
            if self.is_dense(output) {
                return false;
            }
        } else {
            output.extend(bucket.iter().copied());
        }
        true
    }
}

/// Pass-scoped lookup for selector prefixes that must be remembered by the general-sibling scan.
pub(super) struct GeneralSiblingPrefixIndex<'rules> {
    rules: &'rules [Rule],
    by_id: HashMap<&'rules str, Vec<GeneralSiblingPrefix>>,
    by_class: HashMap<&'rules str, Vec<GeneralSiblingPrefix>>,
    by_tag: HashMap<&'rules str, Vec<GeneralSiblingPrefix>>,
    universal: Vec<GeneralSiblingPrefix>,
    selector_count: usize,
}

impl<'rules> GeneralSiblingPrefixIndex<'rules> {
    pub(super) fn new(rules: &'rules [Rule]) -> Self {
        let mut index = Self {
            rules,
            by_id: HashMap::new(),
            by_class: HashMap::new(),
            by_tag: HashMap::new(),
            universal: Vec::new(),
            selector_count: 0,
        };
        for (rule_index, rule) in rules.iter().enumerate() {
            for (selector_index, selector) in rule.selectors.iter().enumerate() {
                let Some(slot) = selector.general_sibling_slot else {
                    continue;
                };
                index.selector_count = index.selector_count.max(usize::from(slot) + 1);
                let Some(prefix_index) = selector.compounds.len().checked_sub(2) else {
                    continue;
                };
                let Some(prefix) = selector.compounds.get(prefix_index) else {
                    continue;
                };
                let candidate = GeneralSiblingPrefix {
                    rule_index,
                    selector_index,
                    slot,
                };
                match prefix.index_key() {
                    SelectorIndexKey::Id(id) => push_prefix_index(&mut index.by_id, id, candidate),
                    SelectorIndexKey::Class(class) => {
                        push_prefix_index(&mut index.by_class, class, candidate)
                    }
                    SelectorIndexKey::Tag(tag) => {
                        push_prefix_index(&mut index.by_tag, tag, candidate)
                    }
                    SelectorIndexKey::Universal => index.universal.push(candidate),
                }
            }
        }
        index
    }

    pub(super) fn mark_prefix_matches(
        &self,
        document: &Document,
        node_id: NodeId,
        element: &ElementData,
        scratch: &mut SelectorMatchScratch,
    ) {
        if self.selector_count == 0 {
            return;
        }
        let Some(parent_id) = document.node(node_id).and_then(|node| node.parent()) else {
            return;
        };
        self.candidate_prefixes(element, &mut scratch.general_sibling_prefix_candidates);
        for candidate_index in 0..scratch.general_sibling_prefix_candidates.len() {
            let candidate = scratch.general_sibling_prefix_candidates[candidate_index];
            let Some(selector) = self
                .rules
                .get(candidate.rule_index)
                .and_then(|rule| rule.selectors.get(candidate.selector_index))
            else {
                continue;
            };
            if selector.matches_general_sibling_prefix(document, node_id, scratch) {
                scratch.mark_general_sibling_prefix(document, parent_id, candidate.slot);
            }
        }
    }

    fn candidate_prefixes(&self, element: &ElementData, output: &mut Vec<GeneralSiblingPrefix>) {
        output.clear();
        output.extend(self.universal.iter().copied());
        if let Some(prefixes) = self.by_tag.get(element.tag_name.as_ref()) {
            output.extend(prefixes.iter().copied());
        } else {
            for (tag_name, prefixes) in &self.by_tag {
                if element.tag_name.eq_ignore_ascii_case(tag_name) {
                    output.extend(prefixes.iter().copied());
                }
            }
        }
        for attribute in &element.attributes {
            match &*attribute.name {
                "id" => {
                    if let Some(prefixes) = self.by_id.get(attribute.value.as_ref()) {
                        output.extend(prefixes.iter().copied());
                    }
                }
                "class" => {
                    for class in attribute.value.split_ascii_whitespace() {
                        if let Some(prefixes) = self.by_class.get(class) {
                            output.extend(prefixes.iter().copied());
                        }
                    }
                }
                _ => {}
            }
        }
        output.sort_unstable();
        output.dedup();
    }
}

/// Assign compact per-pass state slots; an over-budget rule group is discarded atomically.
pub(super) fn assign_general_sibling_slots(rules: &mut Vec<Rule>) -> usize {
    let mut assigned = 0_usize;
    rules.retain_mut(|rule| {
        let required = rule
            .selectors
            .iter()
            .filter(|selector| selector.combinators.last() == Some(&Combinator::GeneralSibling))
            .count();
        let Some(next) = assigned.checked_add(required) else {
            return false;
        };
        if next > MAX_GENERAL_SIBLING_SELECTORS {
            return false;
        }
        for selector in &mut rule.selectors {
            if selector.combinators.last() == Some(&Combinator::GeneralSibling) {
                selector.general_sibling_slot = u8::try_from(assigned).ok();
                assigned += 1;
            }
        }
        true
    });
    assigned
}

fn push_index<'rules>(
    index: &mut HashMap<&'rules str, Vec<usize>>,
    key: &'rules str,
    rule_index: usize,
) {
    if let Some(rule_indices) = index.get_mut(key) {
        rule_indices.push(rule_index);
    } else {
        index.insert(key, vec![rule_index]);
    }
}

fn push_prefix_index<'rules>(
    index: &mut HashMap<&'rules str, Vec<GeneralSiblingPrefix>>,
    key: &'rules str,
    prefix: GeneralSiblingPrefix,
) {
    if let Some(prefixes) = index.get_mut(key) {
        prefixes.push(prefix);
    } else {
        index.insert(key, vec![prefix]);
    }
}

#[cfg(test)]
pub(super) fn parse_stylesheet(source: &str, first_source_order: usize) -> Vec<Rule> {
    parse_stylesheet_for_viewport(source, first_source_order, None)
}

pub(super) fn parse_stylesheet_for_viewport(
    source: &str,
    first_source_order: usize,
    viewport: Option<MediaViewport>,
) -> Vec<Rule> {
    if source.len() > MAX_STYLESHEET_BYTES || first_source_order >= MAX_AUTHOR_RULES {
        return Vec::new();
    }
    let source = strip_comments(source);
    let mut rules = Vec::new();
    parse_rule_list(
        &source,
        0,
        source.len(),
        first_source_order,
        viewport,
        0,
        &mut rules,
    );
    rules
}

fn parse_rule_list(
    source: &str,
    mut cursor: usize,
    end: usize,
    first_source_order: usize,
    viewport: Option<MediaViewport>,
    media_depth: usize,
    rules: &mut Vec<Rule>,
) {
    while cursor < end && first_source_order.saturating_add(rules.len()) < MAX_AUTHOR_RULES {
        let Some(open) = find_unquoted_byte(source, cursor, end, b'{') else {
            break;
        };
        let prelude = &source[cursor..open];

        if let Some(query) = media_query_from_prelude(prelude) {
            let Some(close) = matching_block_end(source, open, end) else {
                break;
            };
            if !query.is_empty()
                && media_depth < MAX_MEDIA_NESTING
                && super::media::matches_media_query_list(query, viewport)
            {
                parse_rule_list(
                    source,
                    open + 1,
                    close,
                    first_source_order,
                    viewport,
                    media_depth + 1,
                    rules,
                );
            }
            cursor = close + 1;
            continue;
        }

        if trim_css_whitespace(prelude).starts_with('@') {
            let Some(close) = matching_block_end(source, open, end) else {
                break;
            };
            cursor = close + 1;
            continue;
        }

        let Some(close) = find_unquoted_byte(source, open + 1, end, b'}') else {
            break;
        };
        if let Some(selectors) = split_selector_list(prelude).and_then(|members| {
            members
                .into_iter()
                .map(parse_selector)
                .collect::<Option<Vec<_>>>()
        }) {
            let declarations =
                parse_declarations_with_importance_for_viewport(&source[open + 1..close], viewport);
            if !declarations.is_empty() {
                rules.push(Rule {
                    selectors,
                    declarations,
                    source_order: first_source_order.saturating_add(rules.len()),
                });
            }
        }
        cursor = close + 1;
    }
}

fn media_query_from_prelude(prelude: &str) -> Option<&str> {
    let prelude = trim_css_whitespace(prelude);
    let media = prelude.get(.."@media".len())?;
    if !media.eq_ignore_ascii_case("@media") {
        return None;
    }
    let query = &prelude["@media".len()..];
    if query
        .as_bytes()
        .first()
        .is_some_and(|byte| !matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b'\x0c'))
    {
        return None;
    }
    Some(trim_css_whitespace(query))
}

fn matching_block_end(source: &str, open: usize, end: usize) -> Option<usize> {
    let mut depth = 0_usize;
    let mut quote = None;
    let mut escaped = false;
    for (relative_index, byte) in source.as_bytes()[open..end].iter().copied().enumerate() {
        if let Some(quote_byte) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == quote_byte {
                quote = None;
            }
            continue;
        }
        match byte {
            b'\'' | b'"' => quote = Some(byte),
            b'{' => depth += 1,
            b'}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(open + relative_index);
                }
            }
            _ => {}
        }
    }
    None
}

fn find_unquoted_byte(source: &str, start: usize, end: usize, needle: u8) -> Option<usize> {
    let mut quote = None;
    let mut escaped = false;
    for (relative_index, byte) in source.as_bytes()[start..end].iter().copied().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if byte == b'\\' {
            escaped = true;
        } else if let Some(quote_byte) = quote {
            if byte == quote_byte {
                quote = None;
            }
        } else if matches!(byte, b'\'' | b'"') {
            quote = Some(byte);
        } else if byte == needle {
            return Some(start + relative_index);
        }
    }
    None
}

fn split_selector_list(source: &str) -> Option<Vec<&str>> {
    let mut selectors = Vec::new();
    let mut start = 0;
    let mut bracket_depth = 0_u8;
    let mut quote = None;
    let mut escaped = false;
    for (index, byte) in source.as_bytes().iter().copied().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        if byte == b'\\' {
            escaped = true;
            continue;
        }
        if let Some(quote_byte) = quote {
            if byte == quote_byte {
                quote = None;
            }
            continue;
        }
        match byte {
            b'\'' | b'"' if bracket_depth > 0 => quote = Some(byte),
            b'[' => bracket_depth = bracket_depth.checked_add(1)?,
            b']' => bracket_depth = bracket_depth.checked_sub(1)?,
            b',' if bracket_depth == 0 => {
                selectors.push(source.get(start..index)?);
                start = index + 1;
            }
            _ => {}
        }
    }
    if quote.is_some() || bracket_depth != 0 {
        return None;
    }
    selectors.push(source.get(start..)?);
    Some(selectors)
}

fn strip_comments(source: &str) -> String {
    let bytes = source.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut cursor = 0;
    let mut quote = None;
    let mut escaped = false;
    while cursor < bytes.len() {
        let byte = bytes[cursor];
        if escaped {
            output.push(byte);
            escaped = false;
            cursor += 1;
        } else if byte == b'\\' {
            output.push(byte);
            escaped = true;
            cursor += 1;
        } else if let Some(quote_byte) = quote {
            output.push(byte);
            if byte == quote_byte {
                quote = None;
            }
            cursor += 1;
        } else if matches!(byte, b'\'' | b'"') {
            output.push(byte);
            quote = Some(byte);
            cursor += 1;
        } else if bytes.get(cursor..cursor + 2) == Some(b"/*") {
            cursor += 2;
            while cursor < bytes.len() && bytes.get(cursor..cursor + 2) != Some(b"*/") {
                let byte = bytes[cursor];
                output.push(if byte == b'\n' || byte == b'\r' {
                    byte
                } else {
                    b' '
                });
                cursor += 1;
            }
            cursor = (cursor + 2).min(bytes.len());
        } else {
            output.push(byte);
            cursor += 1;
        }
    }
    String::from_utf8(output).expect("comment replacement preserves UTF-8 outside comments")
}

fn parse_selector(source: &str) -> Option<Selector> {
    let source = trim_css_whitespace(source);
    if source.is_empty() {
        return None;
    }

    let (source, target) =
        if source
            .get(source.len().saturating_sub("::placeholder".len())..)
            .is_some_and(|suffix| suffix.eq_ignore_ascii_case("::placeholder"))
        {
            let source = &source[..source.len() - "::placeholder".len()];
            if source.as_bytes().last().is_some_and(|byte| {
                is_css_whitespace_byte(*byte) || matches!(byte, b'>' | b'+' | b'~')
            }) {
                return None;
            }
            (
                if source.is_empty() { "*" } else { source },
                SelectorTarget::Placeholder,
            )
        } else {
            (source, SelectorTarget::Element)
        };

    let bytes = source.as_bytes();
    let mut cursor = 0;
    let mut compounds = Vec::new();
    let mut combinators = Vec::new();
    while cursor < bytes.len() {
        let start = cursor;
        while cursor < bytes.len() {
            match bytes[cursor] {
                b'[' => {
                    cursor = attribute_selector_close(source, cursor)?.saturating_add(1);
                }
                b'(' => {
                    cursor = functional_selector_close(source, cursor)?.saturating_add(1);
                }
                b')' => return None,
                b'>' | b'+' | b'~' => break,
                byte if is_css_whitespace_byte(byte) => break,
                _ => cursor += 1,
            }
        }
        compounds.push(parse_compound_selector(source.get(start..cursor)?, true)?);

        let whitespace_start = cursor;
        while cursor < bytes.len() && is_css_whitespace_byte(bytes[cursor]) {
            cursor += 1;
        }
        if cursor == bytes.len() {
            break;
        }
        match bytes[cursor] {
            b'>' => {
                combinators.push(Combinator::Child);
                cursor += 1;
                while cursor < bytes.len() && is_css_whitespace_byte(bytes[cursor]) {
                    cursor += 1;
                }
            }
            b'+' => {
                combinators.push(Combinator::AdjacentSibling);
                cursor += 1;
                while cursor < bytes.len() && is_css_whitespace_byte(bytes[cursor]) {
                    cursor += 1;
                }
            }
            b'~' => {
                combinators.push(Combinator::GeneralSibling);
                cursor += 1;
                while cursor < bytes.len() && is_css_whitespace_byte(bytes[cursor]) {
                    cursor += 1;
                }
            }
            _ if cursor > whitespace_start => combinators.push(Combinator::Descendant),
            _ => return None,
        }
    }

    if compounds.len() != combinators.len() + 1 {
        return None;
    }
    for (combinator_index, combinator) in combinators.iter().copied().enumerate() {
        match combinator {
            Combinator::AdjacentSibling
                if combinator_index + 1 != combinators.len()
                    && combinators.get(combinator_index + 1)
                        != Some(&Combinator::GeneralSibling) =>
            {
                return None;
            }
            Combinator::GeneralSibling if combinator_index + 1 != combinators.len() => {
                return None;
            }
            _ => {}
        }
    }
    let mut specificity =
        compounds
            .iter()
            .fold(Specificity::default(), |mut specificity, compound| {
                let compound_specificity = compound.specificity();
                specificity.0 = specificity.0.saturating_add(compound_specificity.0);
                specificity.1 = specificity.1.saturating_add(compound_specificity.1);
                specificity.2 = specificity.2.saturating_add(compound_specificity.2);
                specificity
            });
    if target == SelectorTarget::Placeholder {
        specificity.2 = specificity.2.saturating_add(1);
    }
    Some(Selector {
        compounds,
        combinators,
        specificity,
        general_sibling_slot: None,
        target,
    })
}

fn parse_compound_selector(source: &str, allow_not: bool) -> Option<CompoundSelector> {
    let bytes = source.as_bytes();
    let mut cursor = 0;
    let mut tag_name = None;
    let mut universal = false;
    let mut ids = Vec::new();
    let mut classes = Vec::new();
    let mut first_child_count = 0_u16;
    let mut last_child_count = 0_u16;
    let mut only_child_count = 0_u16;
    let mut root_count = 0_u16;
    let mut empty_count = 0_u16;
    let mut hover_count = 0_u16;
    let mut focus_count = 0_u16;
    let mut focus_visible_count = 0_u16;
    let mut focus_within_count = 0_u16;
    let mut active_count = 0_u16;
    let mut target_count = 0_u16;
    let mut link_count = 0_u16;
    let mut visited_count = 0_u16;
    let mut enabled_count = 0_u16;
    let mut disabled_count = 0_u16;
    let mut checked_count = 0_u16;
    let mut indeterminate_count = 0_u16;
    let mut required_count = 0_u16;
    let mut optional_count = 0_u16;
    let mut placeholder_shown_count = 0_u16;
    let mut read_only_count = 0_u16;
    let mut read_write_count = 0_u16;
    let mut nth_children = Vec::new();
    let mut nth_last_children = Vec::new();
    let mut of_type_selectors = Vec::new();
    let mut language_tags = Vec::new();
    let mut attribute_selectors = Vec::new();
    let mut not_selectors = Vec::new();

    if bytes.first() == Some(&b'*') {
        universal = true;
        cursor = 1;
    } else if bytes.first().copied().is_some_and(is_ident_start) {
        let end = consume_identifier(bytes, 0)?;
        tag_name = Some(source[..end].to_ascii_lowercase().into_boxed_str());
        cursor = end;
    }

    while cursor < bytes.len() {
        let marker = bytes[cursor];
        if marker == b'[' {
            let (selector, end) = parse_attribute_selector(source, cursor)?;
            attribute_selectors.push(selector);
            cursor = end;
            continue;
        }
        if marker == b':' {
            let start = cursor + 1;
            let end = consume_identifier(bytes, start)?;
            if source[start..end].eq_ignore_ascii_case("first-child") {
                first_child_count = first_child_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("last-child") {
                last_child_count = last_child_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("only-child") {
                only_child_count = only_child_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("root") {
                root_count = root_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("empty") {
                empty_count = empty_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("hover") {
                hover_count = hover_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("focus") {
                focus_count = focus_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("focus-visible") {
                focus_visible_count = focus_visible_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("focus-within") {
                focus_within_count = focus_within_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("active") {
                active_count = active_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("target") {
                target_count = target_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("link") {
                link_count = link_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("visited") {
                visited_count = visited_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("enabled") {
                enabled_count = enabled_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("disabled") {
                disabled_count = disabled_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("checked") {
                checked_count = checked_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("indeterminate") {
                indeterminate_count = indeterminate_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("required") {
                required_count = required_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("optional") {
                optional_count = optional_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("placeholder-shown") {
                placeholder_shown_count = placeholder_shown_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("read-only") {
                read_only_count = read_only_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("read-write") {
                read_write_count = read_write_count.saturating_add(1);
            } else if source[start..end].eq_ignore_ascii_case("nth-child") {
                if bytes.get(end) != Some(&b'(') {
                    return None;
                }
                let argument_end = functional_selector_close(source, end)?;
                nth_children.push(parse_nth_child(source.get(end + 1..argument_end)?)?);
                cursor = argument_end + 1;
                continue;
            } else if source[start..end].eq_ignore_ascii_case("nth-last-child") {
                if bytes.get(end) != Some(&b'(') {
                    return None;
                }
                let argument_end = functional_selector_close(source, end)?;
                nth_last_children.push(parse_nth_child(source.get(end + 1..argument_end)?)?);
                cursor = argument_end + 1;
                continue;
            } else if source[start..end].eq_ignore_ascii_case("first-of-type") {
                of_type_selectors.push(OfTypeSelector::First);
            } else if source[start..end].eq_ignore_ascii_case("last-of-type") {
                of_type_selectors.push(OfTypeSelector::Last);
            } else if source[start..end].eq_ignore_ascii_case("only-of-type") {
                of_type_selectors.push(OfTypeSelector::Only);
            } else if source[start..end].eq_ignore_ascii_case("nth-of-type") {
                if bytes.get(end) != Some(&b'(') {
                    return None;
                }
                let argument_end = functional_selector_close(source, end)?;
                of_type_selectors.push(OfTypeSelector::Nth(parse_nth_child(
                    source.get(end + 1..argument_end)?,
                )?));
                cursor = argument_end + 1;
                continue;
            } else if source[start..end].eq_ignore_ascii_case("nth-last-of-type") {
                if bytes.get(end) != Some(&b'(') {
                    return None;
                }
                let argument_end = functional_selector_close(source, end)?;
                of_type_selectors.push(OfTypeSelector::NthLast(parse_nth_child(
                    source.get(end + 1..argument_end)?,
                )?));
                cursor = argument_end + 1;
                continue;
            } else if source[start..end].eq_ignore_ascii_case("lang") {
                if bytes.get(end) != Some(&b'(') {
                    return None;
                }
                let argument_end = functional_selector_close(source, end)?;
                let argument = trim_css_whitespace(source.get(end + 1..argument_end)?);
                let identifier_end = consume_css21_identifier(argument)?;
                if identifier_end != argument.len() {
                    return None;
                }
                language_tags.push(argument.into());
                cursor = argument_end + 1;
                continue;
            } else if source[start..end].eq_ignore_ascii_case("not") {
                if !allow_not || bytes.get(end) != Some(&b'(') {
                    return None;
                }
                let argument_end = functional_selector_close(source, end)?;
                let argument_source = trim_css_whitespace(source.get(end + 1..argument_end)?);
                not_selectors.push(parse_simple_selector(argument_source)?);
                cursor = argument_end + 1;
                continue;
            } else {
                return None;
            }
            cursor = end;
            continue;
        }
        if marker != b'.' && marker != b'#' {
            return None;
        }
        let start = cursor + 1;
        let end = consume_identifier(bytes, start)?;
        let value = source[start..end].into();
        if marker == b'#' {
            ids.push(value);
        } else {
            classes.push(value);
        }
        cursor = end;
    }

    if tag_name.is_none()
        && ids.is_empty()
        && classes.is_empty()
        && first_child_count == 0
        && last_child_count == 0
        && only_child_count == 0
        && root_count == 0
        && empty_count == 0
        && hover_count == 0
        && focus_count == 0
        && focus_visible_count == 0
        && focus_within_count == 0
        && active_count == 0
        && target_count == 0
        && link_count == 0
        && visited_count == 0
        && enabled_count == 0
        && disabled_count == 0
        && checked_count == 0
        && indeterminate_count == 0
        && required_count == 0
        && optional_count == 0
        && placeholder_shown_count == 0
        && read_only_count == 0
        && read_write_count == 0
        && nth_children.is_empty()
        && nth_last_children.is_empty()
        && of_type_selectors.is_empty()
        && language_tags.is_empty()
        && attribute_selectors.is_empty()
        && !universal
        && not_selectors.is_empty()
    {
        return None;
    }

    Some(CompoundSelector {
        tag_name,
        universal,
        ids,
        classes,
        first_child_count,
        last_child_count,
        only_child_count,
        root_count,
        empty_count,
        hover_count,
        focus_count,
        focus_visible_count,
        focus_within_count,
        active_count,
        target_count,
        link_count,
        visited_count,
        enabled_count,
        disabled_count,
        checked_count,
        indeterminate_count,
        required_count,
        optional_count,
        placeholder_shown_count,
        read_only_count,
        read_write_count,
        nth_children,
        nth_last_children,
        of_type_selectors,
        language_tags,
        attribute_selectors,
        not_selectors: not_selectors.into_boxed_slice(),
    })
}

fn parse_simple_selector(source: &str) -> Option<SimpleSelector> {
    let compound = parse_compound_selector(source, false)?;
    if compound.simple_selector_count() != 1 {
        return None;
    }
    if let Some(tag_name) = compound.tag_name {
        return Some(SimpleSelector::Type(tag_name));
    }
    if compound.universal {
        return Some(SimpleSelector::Universal);
    }
    if let Some(id) = compound.ids.into_iter().next() {
        return Some(SimpleSelector::Id(id));
    }
    if let Some(class) = compound.classes.into_iter().next() {
        return Some(SimpleSelector::Class(class));
    }
    if let Some(attribute) = compound.attribute_selectors.into_iter().next() {
        return Some(SimpleSelector::Attribute(attribute));
    }
    if compound.first_child_count == 1 {
        return Some(SimpleSelector::FirstChild);
    }
    if compound.last_child_count == 1 {
        return Some(SimpleSelector::LastChild);
    }
    if compound.only_child_count == 1 {
        return Some(SimpleSelector::OnlyChild);
    }
    if compound.root_count == 1 {
        return Some(SimpleSelector::Root);
    }
    if compound.empty_count == 1 {
        return Some(SimpleSelector::Empty);
    }
    if let Some(&nth_child) = compound.nth_children.first() {
        return Some(SimpleSelector::NthChild(nth_child));
    }
    if let Some(&nth_child) = compound.nth_last_children.first() {
        return Some(SimpleSelector::NthLastChild(nth_child));
    }
    if let Some(&selector) = compound.of_type_selectors.first() {
        return Some(SimpleSelector::OfType(selector));
    }
    if let Some(language) = compound.language_tags.into_iter().next() {
        return Some(SimpleSelector::Lang(language));
    }
    if compound.hover_count == 1 {
        return Some(SimpleSelector::Hover);
    }
    if compound.focus_count == 1 {
        return Some(SimpleSelector::Focus);
    }
    if compound.focus_visible_count == 1 {
        return Some(SimpleSelector::FocusVisible);
    }
    if compound.focus_within_count == 1 {
        return Some(SimpleSelector::FocusWithin);
    }
    if compound.active_count == 1 {
        return Some(SimpleSelector::Active);
    }
    if compound.target_count == 1 {
        return Some(SimpleSelector::Target);
    }
    if compound.link_count == 1 {
        return Some(SimpleSelector::Link);
    }
    if compound.visited_count == 1 {
        return Some(SimpleSelector::Visited);
    }
    if compound.enabled_count == 1 {
        return Some(SimpleSelector::Enabled);
    }
    if compound.disabled_count == 1 {
        return Some(SimpleSelector::Disabled);
    }
    if compound.checked_count == 1 {
        return Some(SimpleSelector::Checked);
    }
    if compound.indeterminate_count == 1 {
        return Some(SimpleSelector::Indeterminate);
    }
    if compound.required_count == 1 {
        return Some(SimpleSelector::Required);
    }
    if compound.optional_count == 1 {
        return Some(SimpleSelector::Optional);
    }
    if compound.placeholder_shown_count == 1 {
        return Some(SimpleSelector::PlaceholderShown);
    }
    if compound.read_only_count == 1 {
        return Some(SimpleSelector::ReadOnly);
    }
    if compound.read_write_count == 1 {
        return Some(SimpleSelector::ReadWrite);
    }
    None
}

fn consume_css21_identifier(source: &str) -> Option<usize> {
    let mut chars = source.char_indices();
    let (first_index, first) = chars.next()?;
    if first_index != 0 {
        return None;
    }

    let start = if first == '-' {
        let (next_index, next) = chars.next()?;
        if next_index != 1 || !is_css21_name_start(next) {
            return None;
        }
        next_index + next.len_utf8()
    } else if is_css21_name_start(first) {
        first.len_utf8()
    } else {
        return None;
    };

    let mut end = start;
    for (index, character) in chars {
        if !is_css21_name_character(character) {
            break;
        }
        end = index + character.len_utf8();
    }
    Some(end)
}

fn is_css21_name_start(character: char) -> bool {
    character.is_ascii_alphabetic() || character == '_' || character >= '\u{00a0}'
}

fn is_css21_name_character(character: char) -> bool {
    is_css21_name_start(character) || character.is_ascii_digit() || character == '-'
}

fn functional_selector_close(source: &str, open: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    if bytes.get(open) != Some(&b'(') {
        return None;
    }
    let mut depth = 0_usize;
    let mut cursor = open;
    while cursor < bytes.len() {
        match bytes[cursor] {
            b'[' => cursor = attribute_selector_close(source, cursor)?.saturating_add(1),
            b'(' => {
                depth = depth.checked_add(1)?;
                cursor += 1;
            }
            b')' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(cursor);
                }
                cursor += 1;
            }
            _ => cursor += 1,
        }
    }
    None
}

fn parse_attribute_selector(source: &str, open: usize) -> Option<(AttributeSelector, usize)> {
    let close = attribute_selector_close(source, open)?;
    let body = source.get(open + 1..close)?;
    if body.as_bytes().contains(&b'\\') {
        return None;
    }

    let body = trim_css_whitespace(body);
    let bytes = body.as_bytes();
    let name_end = consume_identifier(bytes, 0)?;
    let name = body[..name_end].to_ascii_lowercase().into_boxed_str();
    let mut cursor = name_end;
    skip_css_whitespace(bytes, &mut cursor);
    if cursor == bytes.len() {
        return Some((
            AttributeSelector {
                name,
                operator: None,
                value: Box::default(),
                case_mode: AttributeCaseMode::Sensitive,
            },
            close + 1,
        ));
    }

    let (operator, operator_len) = match bytes.get(cursor..) {
        Some([b'~', b'=', ..]) => (AttributeOperator::Includes, 2),
        Some([b'|', b'=', ..]) => (AttributeOperator::DashMatch, 2),
        Some([b'^', b'=', ..]) => (AttributeOperator::Prefix, 2),
        Some([b'$', b'=', ..]) => (AttributeOperator::Suffix, 2),
        Some([b'*', b'=', ..]) => (AttributeOperator::Substring, 2),
        Some([b'=', ..]) => (AttributeOperator::Equals, 1),
        _ => return None,
    };
    cursor += operator_len;
    skip_css_whitespace(bytes, &mut cursor);
    let value = match bytes.get(cursor).copied()? {
        quote @ (b'\'' | b'"') => {
            cursor += 1;
            let value_start = cursor;
            while bytes.get(cursor).copied() != Some(quote) {
                if cursor == bytes.len() {
                    return None;
                }
                cursor += 1;
            }
            let value_source = body.get(value_start..cursor)?;
            if value_source
                .as_bytes()
                .iter()
                .any(|byte| matches!(byte, b'\n' | b'\r' | b'\x0c'))
            {
                return None;
            }
            let value = value_source.to_owned().into_boxed_str();
            cursor += 1;
            value
        }
        _ => {
            let end = consume_identifier(bytes, cursor)?;
            let value = body.get(cursor..end)?.to_owned().into_boxed_str();
            cursor = end;
            value
        }
    };

    let whitespace_start = cursor;
    skip_css_whitespace(bytes, &mut cursor);
    let case_mode = if cursor == bytes.len() {
        AttributeCaseMode::Sensitive
    } else {
        if cursor == whitespace_start {
            return None;
        }
        let flag_end = consume_identifier(bytes, cursor)?;
        let flag = body.get(cursor..flag_end)?;
        cursor = flag_end;
        skip_css_whitespace(bytes, &mut cursor);
        if cursor != bytes.len() {
            return None;
        }
        if flag.eq_ignore_ascii_case("i") {
            AttributeCaseMode::AsciiInsensitive
        } else if flag.eq_ignore_ascii_case("s") {
            AttributeCaseMode::Sensitive
        } else {
            return None;
        }
    };

    Some((
        AttributeSelector {
            name,
            operator: Some(operator),
            value,
            case_mode,
        },
        close + 1,
    ))
}

fn attribute_selector_close(source: &str, open: usize) -> Option<usize> {
    let bytes = source.as_bytes();
    let mut quote = None;
    let mut escaped = false;
    for (index, byte) in bytes.iter().copied().enumerate().skip(open + 1) {
        if let Some(quote_byte) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == quote_byte {
                quote = None;
            }
            continue;
        }
        match byte {
            b'\\' => escaped = true,
            b'\'' | b'"' => quote = Some(byte),
            b'[' => return None,
            b']' => return Some(index),
            _ => {}
        }
    }
    None
}

fn skip_css_whitespace(bytes: &[u8], cursor: &mut usize) {
    while bytes
        .get(*cursor)
        .copied()
        .is_some_and(is_css_whitespace_byte)
    {
        *cursor += 1;
    }
}

fn contains_css_whitespace(value: &str) -> bool {
    value.as_bytes().iter().copied().any(is_css_whitespace_byte)
}

fn split_css_whitespace(value: &str) -> impl Iterator<Item = &str> {
    value
        .split([' ', '\t', '\n', '\r', '\x0c'])
        .filter(|token| !token.is_empty())
}

fn parse_nth_child(source: &str) -> Option<NthChild> {
    let source = trim_css_whitespace(source);
    if source.eq_ignore_ascii_case("odd") {
        return Some(NthChild { a: 2, b: 1 });
    }
    if source.eq_ignore_ascii_case("even") {
        return Some(NthChild { a: 2, b: 0 });
    }

    let bytes = source.as_bytes();
    let n_index = bytes.iter().position(|byte| matches!(byte, b'n' | b'N'));
    let (a, b) = if let Some(n_index) = n_index {
        if bytes[n_index + 1..]
            .iter()
            .any(|byte| matches!(byte, b'n' | b'N'))
        {
            return None;
        }
        let a_source = &source[..n_index];
        let a = match a_source {
            "" | "+" => 1,
            "-" => -1,
            _ => parse_nth_integer(a_source)?,
        };
        let b_source = trim_css_whitespace(&source[n_index + 1..]);
        let b = if b_source.is_empty() {
            0
        } else {
            let sign = *b_source.as_bytes().first()?;
            if sign != b'+' && sign != b'-' {
                return None;
            }
            parse_nth_signed_digits(sign, trim_css_whitespace(&b_source[1..]))?
        };
        (a, b)
    } else {
        (0, parse_nth_integer(source)?)
    };
    Some(NthChild { a, b })
}

fn parse_nth_integer(source: &str) -> Option<i64> {
    let bytes = source.as_bytes();
    let (sign, digits) = match bytes.first().copied() {
        Some(b'+') => (b'+', &source[1..]),
        Some(b'-') => (b'-', &source[1..]),
        Some(_) => (b'+', source),
        None => return None,
    };
    parse_nth_signed_digits(sign, digits)
}

fn parse_nth_signed_digits(sign: u8, digits: &str) -> Option<i64> {
    let bytes = digits.as_bytes();
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let magnitude = bytes.iter().try_fold(0_u64, |value, digit| {
        value.checked_mul(10)?.checked_add(u64::from(*digit - b'0'))
    })?;
    if sign == b'-' {
        if magnitude == i64::MAX as u64 + 1 {
            Some(i64::MIN)
        } else {
            i64::try_from(magnitude).ok()?.checked_neg()
        }
    } else {
        i64::try_from(magnitude).ok()
    }
}

fn is_css_whitespace_byte(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b'\x0c')
}

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || byte == b'-'
}

fn is_ident_continue(byte: u8) -> bool {
    is_ident_start(byte) || byte.is_ascii_digit()
}

fn parse_overflow_value(value: &str) -> Option<Overflow> {
    match value.to_ascii_lowercase().as_str() {
        "visible" => Some(Overflow::Visible),
        "hidden" => Some(Overflow::Hidden),
        "clip" => Some(Overflow::Clip),
        "auto" | "overlay" => Some(Overflow::Auto),
        "scroll" => Some(Overflow::Scroll),
        _ => None,
    }
}

fn parse_overflow_shorthand(value: &str) -> Option<(Overflow, Overflow)> {
    let mut values = value
        .split([' ', '\t', '\n', '\r', '\x0c'])
        .filter(|value| !value.is_empty());
    let overflow_x = parse_overflow_value(values.next()?)?;
    let overflow_y = match values.next() {
        Some(value) => parse_overflow_value(value)?,
        None => overflow_x,
    };
    if values.next().is_some() {
        return None;
    }
    Some((overflow_x, overflow_y))
}

fn parse_single_overflow_value(value: &str) -> Option<Overflow> {
    let mut values = value
        .split([' ', '\t', '\n', '\r', '\x0c'])
        .filter(|value| !value.is_empty());
    let overflow = parse_overflow_value(values.next()?)?;
    values.next().is_none().then_some(overflow)
}

fn parse_overscroll_behavior(
    source: &str,
) -> Option<(OverscrollBehaviorValue, OverscrollBehaviorValue)> {
    let mut components = [""; 2];
    let count = split_top_level_components(source, &mut components)?;
    if !(1..=2).contains(&count) {
        return None;
    }
    let x = parse_single_overscroll_behavior_value(components[0])?;
    let y = if count == 2 {
        parse_single_overscroll_behavior_value(components[1])?
    } else {
        x
    };
    Some((x, y))
}

fn parse_single_overscroll_behavior_value(source: &str) -> Option<OverscrollBehaviorValue> {
    let source = trim_css_whitespace(source);
    if source.eq_ignore_ascii_case("inherit") {
        return Some(OverscrollBehaviorValue::Inherit);
    }
    let value = if ["auto", "initial", "unset", "revert"]
        .iter()
        .any(|keyword| source.eq_ignore_ascii_case(keyword))
    {
        OverscrollBehavior::Auto
    } else if source.eq_ignore_ascii_case("contain") {
        OverscrollBehavior::Contain
    } else if source.eq_ignore_ascii_case("none") {
        OverscrollBehavior::None
    } else {
        return None;
    };
    Some(OverscrollBehaviorValue::Value(value))
}

fn consume_identifier(bytes: &[u8], start: usize) -> Option<usize> {
    if !bytes.get(start).copied().is_some_and(is_ident_start) {
        return None;
    }
    let mut end = start + 1;
    while bytes.get(end).copied().is_some_and(is_ident_continue) {
        end += 1;
    }
    Some(end)
}

#[cfg(test)]
pub(super) fn parse_declarations(source: &str) -> Vec<Property> {
    parse_declarations_with_importance(source)
        .into_iter()
        .map(|declaration| declaration.property)
        .collect()
}

#[cfg(test)]
pub(super) fn parse_declarations_with_importance(source: &str) -> Vec<Declaration> {
    parse_declarations_with_importance_for_viewport(source, None)
}

pub(super) fn parse_declarations_with_importance_for_viewport(
    source: &str,
    viewport: Option<MediaViewport>,
) -> Vec<Declaration> {
    let mut declarations = Vec::new();
    for declaration in source.split(';') {
        let Some((name, value)) = declaration.split_once(':') else {
            continue;
        };
        let name = trim_css_whitespace(name);
        let (value, important) = parse_important_annotation(trim_css_whitespace(value));
        let parsed = match name.to_ascii_lowercase().as_str() {
            "color" if value.eq_ignore_ascii_case("currentcolor") => {
                vec![Property::ColorCurrentColor]
            }
            "color" if value.eq_ignore_ascii_case("inherit") => vec![Property::ColorInherit],
            "color" => parse_color(value)
                .map(Property::Color)
                .into_iter()
                .collect(),
            "opacity" => parse_opacity(value)
                .map(Property::Opacity)
                .into_iter()
                .collect(),
            "caret-color" => parse_caret_color(value)
                .map(Property::CaretColor)
                .into_iter()
                .collect(),
            "background-color" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BackgroundColorInherit]
            }
            "background-color"
                if ["initial", "unset"]
                    .iter()
                    .any(|keyword| value.eq_ignore_ascii_case(keyword)) =>
            {
                vec![Property::BackgroundColor(Some(Color::TRANSPARENT))]
            }
            "background-color" => parse_color_or_current_color(value)
                .map(Property::BackgroundColor)
                .into_iter()
                .collect(),
            "background" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BackgroundShorthandInherit]
            }
            "background" => parse_background_shorthand(value)
                .map(Property::BackgroundShorthand)
                .into_iter()
                .collect(),
            "background-clip" => match value {
                value if value.eq_ignore_ascii_case("inherit") => {
                    vec![Property::BackgroundClipInherit]
                }
                value if value.eq_ignore_ascii_case("border-box") => {
                    vec![Property::BackgroundClip(BackgroundClip::BorderBox)]
                }
                value if value.eq_ignore_ascii_case("padding-box") => {
                    vec![Property::BackgroundClip(BackgroundClip::PaddingBox)]
                }
                value if value.eq_ignore_ascii_case("content-box") => {
                    vec![Property::BackgroundClip(BackgroundClip::ContentBox)]
                }
                value
                    if value.eq_ignore_ascii_case("initial")
                        || value.eq_ignore_ascii_case("unset") =>
                {
                    vec![Property::BackgroundClip(BackgroundClip::BorderBox)]
                }
                _ => Vec::new(),
            },
            "outline-color" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::OutlineColorInherit]
            }
            "outline-color"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::OutlineColor(None)]
            }
            "outline-color" => parse_border_color(value)
                .map(Property::OutlineColor)
                .into_iter()
                .collect(),
            "outline-style" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::OutlineStyleInherit]
            }
            "outline-style"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::OutlineStyle(OutlineStyle::None)]
            }
            "outline-style" => parse_outline_style_value(value)
                .map(Property::OutlineStyle)
                .into_iter()
                .collect(),
            "outline-width" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::OutlineWidthInherit]
            }
            "outline-width"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::OutlineWidth(OutlineLengthValue::Absolute(3.0))]
            }
            "outline-width" => parse_outline_width_value(value)
                .map(Property::OutlineWidth)
                .into_iter()
                .collect(),
            "outline-offset" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::OutlineOffsetInherit]
            }
            "outline-offset"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::OutlineOffset(OutlineLengthValue::Absolute(0.0))]
            }
            "outline-offset" => parse_outline_offset_value(value)
                .map(Property::OutlineOffset)
                .into_iter()
                .collect(),
            "outline" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::OutlineInherit]
            }
            "outline"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![
                    Property::OutlineWidth(OutlineLengthValue::Absolute(3.0)),
                    Property::OutlineStyle(OutlineStyle::None),
                    Property::OutlineColor(None),
                ]
            }
            "outline" => parse_outline_shorthand(value)
                .map(Property::OutlineShorthand)
                .into_iter()
                .collect(),
            "border-color" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderColorInherit]
            }
            "border-color"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderColor([None; 4])]
            }
            "border-color" => parse_border_colors(value)
                .map(Property::BorderColor)
                .into_iter()
                .collect(),
            "border-top-color" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderTopColorInherit]
            }
            "border-top-color"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderTopColor(None)]
            }
            "border-top-color" => parse_border_color(value)
                .map(Property::BorderTopColor)
                .into_iter()
                .collect(),
            "border-right-color" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderRightColorInherit]
            }
            "border-right-color"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderRightColor(None)]
            }
            "border-right-color" => parse_border_color(value)
                .map(Property::BorderRightColor)
                .into_iter()
                .collect(),
            "border-bottom-color" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderBottomColorInherit]
            }
            "border-bottom-color"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderBottomColor(None)]
            }
            "border-bottom-color" => parse_border_color(value)
                .map(Property::BorderBottomColor)
                .into_iter()
                .collect(),
            "border-left-color" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderLeftColorInherit]
            }
            "border-left-color"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderLeftColor(None)]
            }
            "border-left-color" => parse_border_color(value)
                .map(Property::BorderLeftColor)
                .into_iter()
                .collect(),
            "border-style" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderStylesInherit]
            }
            "border-style"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderStyles([BorderStyle::None; 4])]
            }
            "border-style" => parse_border_styles(value)
                .map(Property::BorderStyles)
                .into_iter()
                .collect(),
            "border-top-style" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderTopStyleInherit]
            }
            "border-top-style"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderTopStyle(BorderStyle::None)]
            }
            "border-top-style" => parse_border_style_value(value)
                .map(Property::BorderTopStyle)
                .into_iter()
                .collect(),
            "border-right-style" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderRightStyleInherit]
            }
            "border-right-style"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderRightStyle(BorderStyle::None)]
            }
            "border-right-style" => parse_border_style_value(value)
                .map(Property::BorderRightStyle)
                .into_iter()
                .collect(),
            "border-bottom-style" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderBottomStyleInherit]
            }
            "border-bottom-style"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderBottomStyle(BorderStyle::None)]
            }
            "border-bottom-style" => parse_border_style_value(value)
                .map(Property::BorderBottomStyle)
                .into_iter()
                .collect(),
            "border-left-style" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderLeftStyleInherit]
            }
            "border-left-style"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderLeftStyle(BorderStyle::None)]
            }
            "border-left-style" => parse_border_style_value(value)
                .map(Property::BorderLeftStyle)
                .into_iter()
                .collect(),
            "border-width" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderWidthsInherit]
            }
            "border-width"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderWidths([3.0; 4])]
            }
            "border-width" => parse_border_width_properties(value).unwrap_or_default(),
            "border-top-width" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderTopWidthInherit]
            }
            "border-top-width"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderTopWidth(SpacingLength::Absolute(3.0))]
            }
            "border-top-width" => parse_border_width_value(value)
                .map(Property::BorderTopWidth)
                .into_iter()
                .collect(),
            "border-right-width" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderRightWidthInherit]
            }
            "border-right-width"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderRightWidth(SpacingLength::Absolute(3.0))]
            }
            "border-right-width" => parse_border_width_value(value)
                .map(Property::BorderRightWidth)
                .into_iter()
                .collect(),
            "border-bottom-width" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderBottomWidthInherit]
            }
            "border-bottom-width"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderBottomWidth(SpacingLength::Absolute(3.0))]
            }
            "border-bottom-width" => parse_border_width_value(value)
                .map(Property::BorderBottomWidth)
                .into_iter()
                .collect(),
            "border-left-width" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderLeftWidthInherit]
            }
            "border-left-width"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderLeftWidth(SpacingLength::Absolute(3.0))]
            }
            "border-left-width" => parse_border_width_value(value)
                .map(Property::BorderLeftWidth)
                .into_iter()
                .collect(),
            "border" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderInherit]
            }
            "border" => parse_border_shorthand(value).unwrap_or_default(),
            "border-top" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderTopInherit]
            }
            "border-top" => parse_border_side_shorthand(value, 0)
                .map(|properties| properties.into_iter().collect())
                .unwrap_or_default(),
            "border-right" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderRightInherit]
            }
            "border-right" => parse_border_side_shorthand(value, 1)
                .map(|properties| properties.into_iter().collect())
                .unwrap_or_default(),
            "border-bottom" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderBottomInherit]
            }
            "border-bottom" => parse_border_side_shorthand(value, 2)
                .map(|properties| properties.into_iter().collect())
                .unwrap_or_default(),
            "border-left" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderLeftInherit]
            }
            "border-left" => parse_border_side_shorthand(value, 3)
                .map(|properties| properties.into_iter().collect())
                .unwrap_or_default(),
            "border-radius" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderRadiusInherit]
            }
            "border-radius"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderRadius([RadiusPairValue::ZERO; 4])]
            }
            "border-radius" => parse_border_radius(value)
                .map(Property::BorderRadius)
                .into_iter()
                .collect(),
            "border-top-left-radius" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderTopLeftRadiusInherit]
            }
            "border-top-left-radius"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderTopLeftRadius(RadiusPairValue::ZERO)]
            }
            "border-top-left-radius" => parse_border_corner_radius(value)
                .map(Property::BorderTopLeftRadius)
                .into_iter()
                .collect(),
            "border-top-right-radius" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderTopRightRadiusInherit]
            }
            "border-top-right-radius"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderTopRightRadius(RadiusPairValue::ZERO)]
            }
            "border-top-right-radius" => parse_border_corner_radius(value)
                .map(Property::BorderTopRightRadius)
                .into_iter()
                .collect(),
            "border-bottom-right-radius" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderBottomRightRadiusInherit]
            }
            "border-bottom-right-radius"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderBottomRightRadius(RadiusPairValue::ZERO)]
            }
            "border-bottom-right-radius" => parse_border_corner_radius(value)
                .map(Property::BorderBottomRightRadius)
                .into_iter()
                .collect(),
            "border-bottom-left-radius" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::BorderBottomLeftRadiusInherit]
            }
            "border-bottom-left-radius"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::BorderBottomLeftRadius(RadiusPairValue::ZERO)]
            }
            "border-bottom-left-radius" => parse_border_corner_radius(value)
                .map(Property::BorderBottomLeftRadius)
                .into_iter()
                .collect(),
            "display" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::DisplayInherit]
            }
            "display"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::Display(Display::Inline)]
            }
            "display" => match value.to_ascii_lowercase().as_str() {
                "none" => Some(Property::Display(Display::None)),
                "inline" => Some(Property::Display(Display::Inline)),
                "block" => Some(Property::Display(Display::Block)),
                "flex" => Some(Property::Display(Display::Flex)),
                _ => None,
            }
            .into_iter()
            .collect(),
            "flex-direction" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::FlexDirectionInherit]
            }
            "flex-direction"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::FlexDirection(FlexDirection::Row)]
            }
            "flex-direction" => parse_flex_direction(value)
                .map(Property::FlexDirection)
                .into_iter()
                .collect(),
            "flex-wrap" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::FlexWrapInherit]
            }
            "flex-wrap"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::FlexWrap(FlexWrap::NoWrap)]
            }
            "flex-wrap" => parse_flex_wrap(value)
                .map(Property::FlexWrap)
                .into_iter()
                .collect(),
            "order" if value.eq_ignore_ascii_case("inherit") => vec![Property::OrderInherit],
            "order"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::Order(0)]
            }
            "order" => parse_nth_integer(trim_css_whitespace(value))
                .and_then(|value| i32::try_from(value).ok())
                .map(Property::Order)
                .into_iter()
                .collect(),
            "flex-flow" if trim_css_whitespace(value).eq_ignore_ascii_case("inherit") => {
                vec![Property::FlexFlowInherit]
            }
            "flex-flow"
                if trim_css_whitespace(value).eq_ignore_ascii_case("initial")
                    || trim_css_whitespace(value).eq_ignore_ascii_case("unset") =>
            {
                vec![Property::FlexFlow {
                    direction: FlexDirection::Row,
                    wrap: FlexWrap::NoWrap,
                }]
            }
            "flex-flow" => parse_flex_flow_shorthand(value).into_iter().collect(),
            "flex" => parse_flex_shorthand(value).into_iter().collect(),
            "flex-basis"
                if value
                    .trim_matches(is_css_whitespace)
                    .eq_ignore_ascii_case("inherit") =>
            {
                vec![Property::FlexBasisInherit]
            }
            "flex-basis"
                if value
                    .trim_matches(is_css_whitespace)
                    .eq_ignore_ascii_case("initial")
                    || value
                        .trim_matches(is_css_whitespace)
                        .eq_ignore_ascii_case("unset") =>
            {
                vec![Property::FlexBasis(FlexBasis::Auto)]
            }
            "flex-basis" => parse_flex_basis(value)
                .map(Property::FlexBasis)
                .into_iter()
                .collect(),
            "flex-grow" if trim_css_whitespace(value).eq_ignore_ascii_case("inherit") => {
                vec![Property::FlexGrowInherit]
            }
            "flex-grow"
                if trim_css_whitespace(value).eq_ignore_ascii_case("initial")
                    || trim_css_whitespace(value).eq_ignore_ascii_case("unset") =>
            {
                vec![Property::FlexGrow(0.0)]
            }
            "flex-grow" => parse_css_number(trim_css_whitespace(value))
                .filter(|factor| {
                    factor.is_finite() && *factor >= 0.0 && *factor <= f64::from(f32::MAX)
                })
                .map(|factor| Property::FlexGrow(factor as f32))
                .into_iter()
                .collect(),
            "flex-shrink" if trim_css_whitespace(value).eq_ignore_ascii_case("inherit") => {
                vec![Property::FlexShrinkInherit]
            }
            "flex-shrink"
                if trim_css_whitespace(value).eq_ignore_ascii_case("initial")
                    || trim_css_whitespace(value).eq_ignore_ascii_case("unset") =>
            {
                vec![Property::FlexShrink(1.0)]
            }
            "flex-shrink" => parse_css_number(trim_css_whitespace(value))
                .filter(|factor| {
                    factor.is_finite() && *factor >= 0.0 && *factor <= f64::from(f32::MAX)
                })
                .map(|factor| Property::FlexShrink(factor as f32))
                .into_iter()
                .collect(),
            "visibility" => match value.to_ascii_lowercase().as_str() {
                "visible" => Some(Property::Visibility(Visibility::Visible)),
                "hidden" => Some(Property::Visibility(Visibility::Hidden)),
                _ => None,
            }
            .into_iter()
            .collect(),
            "pointer-events" => match value.to_ascii_lowercase().as_str() {
                "auto" => Some(Property::PointerEvents(PointerEvents::Auto)),
                "none" => Some(Property::PointerEvents(PointerEvents::None)),
                _ => None,
            }
            .into_iter()
            .collect(),
            "overflow" => parse_overflow_shorthand(value)
                .map(|(x, y)| vec![Property::Overflow { x, y }])
                .unwrap_or_default(),
            "overflow-x" => parse_single_overflow_value(value)
                .map(Property::OverflowX)
                .into_iter()
                .collect(),
            "overflow-y" => parse_single_overflow_value(value)
                .map(Property::OverflowY)
                .into_iter()
                .collect(),
            "overscroll-behavior" => parse_overscroll_behavior(value)
                .map(|(x, y)| vec![Property::OverscrollBehavior { x, y }])
                .unwrap_or_default(),
            "overscroll-behavior-x" => parse_single_overscroll_behavior_value(value)
                .map(Property::OverscrollBehaviorX)
                .into_iter()
                .collect(),
            "overscroll-behavior-y" => parse_single_overscroll_behavior_value(value)
                .map(Property::OverscrollBehaviorY)
                .into_iter()
                .collect(),
            "scrollbar-width" => parse_scrollbar_width(value)
                .map(Property::ScrollbarWidth)
                .into_iter()
                .collect(),
            "scrollbar-color" => parse_scrollbar_color(value)
                .map(Property::ScrollbarColor)
                .into_iter()
                .collect(),
            "justify-content" if trim_css_whitespace(value).eq_ignore_ascii_case("inherit") => {
                vec![Property::JustifyContentInherit]
            }
            "justify-content"
                if trim_css_whitespace(value).eq_ignore_ascii_case("initial")
                    || trim_css_whitespace(value).eq_ignore_ascii_case("unset") =>
            {
                vec![Property::JustifyContent(JustifyContent::Normal)]
            }
            "justify-content" => parse_justify_content_value(value)
                .map(Property::JustifyContent)
                .into_iter()
                .collect(),
            "align-items" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::AlignItemsInherit]
            }
            "align-items"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::AlignItems(AlignItems::Stretch)]
            }
            "align-items" => match value.to_ascii_lowercase().as_str() {
                "flex-start" => Some(Property::AlignItems(AlignItems::FlexStart)),
                "start" => Some(Property::AlignItems(AlignItems::Start)),
                "center" => Some(Property::AlignItems(AlignItems::Center)),
                "flex-end" => Some(Property::AlignItems(AlignItems::FlexEnd)),
                "end" => Some(Property::AlignItems(AlignItems::End)),
                "stretch" => Some(Property::AlignItems(AlignItems::Stretch)),
                _ => None,
            }
            .into_iter()
            .collect(),
            "align-content" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::AlignContentInherit]
            }
            "align-content"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::AlignContent(AlignContent::Stretch)]
            }
            "align-content" => match value.to_ascii_lowercase().as_str() {
                "flex-start" => Some(Property::AlignContent(AlignContent::FlexStart)),
                "flex-end" => Some(Property::AlignContent(AlignContent::FlexEnd)),
                "center" => Some(Property::AlignContent(AlignContent::Center)),
                "space-between" => Some(Property::AlignContent(AlignContent::SpaceBetween)),
                "space-around" => Some(Property::AlignContent(AlignContent::SpaceAround)),
                "stretch" => Some(Property::AlignContent(AlignContent::Stretch)),
                _ => None,
            }
            .into_iter()
            .collect(),
            "align-self" if value.eq_ignore_ascii_case("inherit") => {
                vec![Property::AlignSelfInherit]
            }
            "align-self"
                if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("unset") =>
            {
                vec![Property::AlignSelf(AlignSelf::Auto)]
            }
            "align-self" => match value.to_ascii_lowercase().as_str() {
                "auto" => Some(Property::AlignSelf(AlignSelf::Auto)),
                "flex-start" => Some(Property::AlignSelf(AlignSelf::FlexStart)),
                "start" => Some(Property::AlignSelf(AlignSelf::Start)),
                "center" => Some(Property::AlignSelf(AlignSelf::Center)),
                "flex-end" => Some(Property::AlignSelf(AlignSelf::FlexEnd)),
                "end" => Some(Property::AlignSelf(AlignSelf::End)),
                "stretch" => Some(Property::AlignSelf(AlignSelf::Stretch)),
                _ => None,
            }
            .into_iter()
            .collect(),
            "row-gap" => parse_gap_value(value)
                .map(Property::RowGap)
                .into_iter()
                .collect(),
            "column-gap" => parse_gap_value(value)
                .map(Property::ColumnGap)
                .into_iter()
                .collect(),
            "gap" => parse_gap_shorthand(value),
            "cursor" => match value.to_ascii_lowercase().as_str() {
                "auto" => Some(Property::Cursor(Cursor::Auto)),
                "none" => Some(Property::Cursor(Cursor::None)),
                "default" => Some(Property::Cursor(Cursor::Default)),
                "context-menu" => Some(Property::Cursor(Cursor::ContextMenu)),
                "help" => Some(Property::Cursor(Cursor::Help)),
                "pointer" => Some(Property::Cursor(Cursor::Pointer)),
                "progress" => Some(Property::Cursor(Cursor::Progress)),
                "wait" => Some(Property::Cursor(Cursor::Wait)),
                "cell" => Some(Property::Cursor(Cursor::Cell)),
                "crosshair" => Some(Property::Cursor(Cursor::Crosshair)),
                "text" => Some(Property::Cursor(Cursor::Text)),
                "vertical-text" => Some(Property::Cursor(Cursor::VerticalText)),
                "alias" => Some(Property::Cursor(Cursor::Alias)),
                "copy" => Some(Property::Cursor(Cursor::Copy)),
                "move" => Some(Property::Cursor(Cursor::Move)),
                "no-drop" => Some(Property::Cursor(Cursor::NoDrop)),
                "not-allowed" => Some(Property::Cursor(Cursor::NotAllowed)),
                "grab" => Some(Property::Cursor(Cursor::Grab)),
                "grabbing" => Some(Property::Cursor(Cursor::Grabbing)),
                "e-resize" => Some(Property::Cursor(Cursor::EResize)),
                "n-resize" => Some(Property::Cursor(Cursor::NResize)),
                "ne-resize" => Some(Property::Cursor(Cursor::NeResize)),
                "nw-resize" => Some(Property::Cursor(Cursor::NwResize)),
                "s-resize" => Some(Property::Cursor(Cursor::SResize)),
                "se-resize" => Some(Property::Cursor(Cursor::SeResize)),
                "sw-resize" => Some(Property::Cursor(Cursor::SwResize)),
                "w-resize" => Some(Property::Cursor(Cursor::WResize)),
                "ew-resize" => Some(Property::Cursor(Cursor::EwResize)),
                "ns-resize" => Some(Property::Cursor(Cursor::NsResize)),
                "nesw-resize" => Some(Property::Cursor(Cursor::NeswResize)),
                "nwse-resize" => Some(Property::Cursor(Cursor::NwseResize)),
                "col-resize" => Some(Property::Cursor(Cursor::ColResize)),
                "row-resize" => Some(Property::Cursor(Cursor::RowResize)),
                "all-scroll" => Some(Property::Cursor(Cursor::AllScroll)),
                "zoom-in" => Some(Property::Cursor(Cursor::ZoomIn)),
                "zoom-out" => Some(Property::Cursor(Cursor::ZoomOut)),
                _ => None,
            }
            .into_iter()
            .collect(),
            "user-select" => match value.to_ascii_lowercase().as_str() {
                "auto" => Some(Property::UserSelect(UserSelect::Auto)),
                "text" => Some(Property::UserSelect(UserSelect::Text)),
                "none" => Some(Property::UserSelect(UserSelect::None)),
                _ => None,
            }
            .into_iter()
            .collect(),
            "box-sizing" => match value.to_ascii_lowercase().as_str() {
                "content-box" => Some(Property::BoxSizing(BoxSizing::ContentBox)),
                "border-box" => Some(Property::BoxSizing(BoxSizing::BorderBox)),
                _ => None,
            }
            .into_iter()
            .collect(),
            "object-fit" => match value.to_ascii_lowercase().as_str() {
                "fill" => Some(Property::ObjectFit(ObjectFit::Fill)),
                "contain" => Some(Property::ObjectFit(ObjectFit::Contain)),
                "cover" => Some(Property::ObjectFit(ObjectFit::Cover)),
                "none" => Some(Property::ObjectFit(ObjectFit::None)),
                "scale-down" => Some(Property::ObjectFit(ObjectFit::ScaleDown)),
                _ => None,
            }
            .into_iter()
            .collect(),
            "object-position" => parse_object_position(value)
                .map(Property::ObjectPosition)
                .into_iter()
                .collect(),
            "text-decoration" => parse_text_decoration_shorthand(value),
            "text-decoration-line" => parse_text_decoration_line_list(value)
                .map(Property::TextDecorationLine)
                .into_iter()
                .collect(),
            "text-decoration-style" => parse_text_decoration_style(value)
                .map(Property::TextDecorationStyle)
                .into_iter()
                .collect(),
            "text-decoration-color" => parse_color_or_current_color(value)
                .map(Property::TextDecorationColor)
                .into_iter()
                .collect(),
            "text-align" => match value.to_ascii_lowercase().as_str() {
                "left" => Some(Property::TextAlign(TextAlign::Left)),
                "center" => Some(Property::TextAlign(TextAlign::Center)),
                "right" => Some(Property::TextAlign(TextAlign::Right)),
                "start" => Some(Property::TextAlign(TextAlign::Start)),
                "end" => Some(Property::TextAlign(TextAlign::End)),
                "justify" => Some(Property::TextAlign(TextAlign::Justify)),
                "justify-all" => Some(Property::TextAlignJustifyAll),
                _ => None,
            }
            .into_iter()
            .collect(),
            "text-align-last" => match value.to_ascii_lowercase().as_str() {
                "auto" => Some(Property::TextAlignLast(TextAlignLast::Auto)),
                "left" => Some(Property::TextAlignLast(TextAlignLast::Left)),
                "center" => Some(Property::TextAlignLast(TextAlignLast::Center)),
                "right" => Some(Property::TextAlignLast(TextAlignLast::Right)),
                "start" => Some(Property::TextAlignLast(TextAlignLast::Start)),
                "end" => Some(Property::TextAlignLast(TextAlignLast::End)),
                "justify" => Some(Property::TextAlignLast(TextAlignLast::Justify)),
                _ => None,
            }
            .into_iter()
            .collect(),
            "text-justify" => {
                let value = trim_css_whitespace(value);
                if value.eq_ignore_ascii_case("initial") {
                    vec![Property::TextJustify(TextJustify::Auto)]
                } else if value.eq_ignore_ascii_case("inherit")
                    || value.eq_ignore_ascii_case("unset")
                {
                    vec![Property::TextJustifyInherit]
                } else {
                    match value.to_ascii_lowercase().as_str() {
                        "auto" => Some(Property::TextJustify(TextJustify::Auto)),
                        "none" => Some(Property::TextJustify(TextJustify::None)),
                        "inter-word" => Some(Property::TextJustify(TextJustify::InterWord)),
                        "inter-character" | "distribute" => {
                            Some(Property::TextJustify(TextJustify::InterCharacter))
                        }
                        _ => None,
                    }
                    .into_iter()
                    .collect()
                }
            }
            "text-indent" => parse_text_indent_value(value)
                .map(Property::TextIndent)
                .into_iter()
                .collect(),
            "word-spacing" => parse_word_spacing(value)
                .map(Property::WordSpacing)
                .into_iter()
                .collect(),
            "letter-spacing" => parse_letter_spacing(value)
                .map(Property::LetterSpacing)
                .into_iter()
                .collect(),
            "white-space" => match value.to_ascii_lowercase().as_str() {
                "normal" => Some(Property::WhiteSpace(WhiteSpace::Normal)),
                "nowrap" => Some(Property::WhiteSpace(WhiteSpace::NoWrap)),
                "pre" => Some(Property::WhiteSpace(WhiteSpace::Pre)),
                "pre-line" => Some(Property::WhiteSpace(WhiteSpace::PreLine)),
                "pre-wrap" => Some(Property::WhiteSpace(WhiteSpace::PreWrap)),
                "break-spaces" => Some(Property::WhiteSpace(WhiteSpace::BreakSpaces)),
                _ => None,
            }
            .into_iter()
            .collect(),
            "text-transform" => parse_text_transform(value).into_iter().collect(),
            "tab-size" => parse_tab_size(value)
                .map(Property::TabSize)
                .into_iter()
                .collect(),
            "overflow-wrap" | "word-wrap" => match value.to_ascii_lowercase().as_str() {
                "normal" => Some(Property::OverflowWrap(OverflowWrap::Normal)),
                "anywhere" => Some(Property::OverflowWrap(OverflowWrap::Anywhere)),
                "break-word" => Some(Property::OverflowWrap(OverflowWrap::BreakWord)),
                _ => None,
            }
            .into_iter()
            .collect(),
            "word-break" => match value.to_ascii_lowercase().as_str() {
                "normal" => Some(Property::WordBreak(WordBreak::Normal)),
                "keep-all" => Some(Property::WordBreak(WordBreak::KeepAll)),
                "break-all" => Some(Property::WordBreak(WordBreak::BreakAll)),
                _ => None,
            }
            .into_iter()
            .collect(),
            "line-break" => {
                let value = trim_css_whitespace(value);
                if value.eq_ignore_ascii_case("initial") {
                    vec![Property::LineBreak(LineBreak::Auto)]
                } else if value.eq_ignore_ascii_case("inherit")
                    || value.eq_ignore_ascii_case("unset")
                {
                    vec![Property::LineBreakInherit]
                } else {
                    match value.to_ascii_lowercase().as_str() {
                        "auto" => Some(Property::LineBreak(LineBreak::Auto)),
                        "loose" => Some(Property::LineBreak(LineBreak::Loose)),
                        "normal" => Some(Property::LineBreak(LineBreak::Normal)),
                        "strict" => Some(Property::LineBreak(LineBreak::Strict)),
                        "anywhere" => Some(Property::LineBreak(LineBreak::Anywhere)),
                        _ => None,
                    }
                    .into_iter()
                    .collect()
                }
            }
            "hyphens" => {
                let value = trim_css_whitespace(value);
                if value.eq_ignore_ascii_case("initial") {
                    vec![Property::Hyphens(Hyphens::Manual)]
                } else if value.eq_ignore_ascii_case("inherit")
                    || value.eq_ignore_ascii_case("unset")
                {
                    vec![Property::HyphensInherit]
                } else {
                    match value.to_ascii_lowercase().as_str() {
                        "none" => Some(Property::Hyphens(Hyphens::None)),
                        "manual" => Some(Property::Hyphens(Hyphens::Manual)),
                        _ => None,
                    }
                    .into_iter()
                    .collect()
                }
            }
            "vertical-align" => match value.to_ascii_lowercase().as_str() {
                "baseline" => Some(Property::VerticalAlign(VerticalAlign::Baseline)),
                "top" => Some(Property::VerticalAlign(VerticalAlign::Top)),
                "bottom" => Some(Property::VerticalAlign(VerticalAlign::Bottom)),
                _ => None,
            }
            .into_iter()
            .collect(),
            "position" => match value.to_ascii_lowercase().as_str() {
                "static" => Some(Property::Position(Position::Static)),
                "relative" => Some(Property::Position(Position::Relative)),
                "absolute" => Some(Property::Position(Position::Absolute)),
                "fixed" => Some(Property::Position(Position::Fixed)),
                _ => None,
            }
            .into_iter()
            .collect(),
            "left" => parse_offset(value)
                .map(|offset| inset_side_property(InsetSide::Left, offset))
                .into_iter()
                .collect(),
            "right" => parse_offset(value)
                .map(|offset| inset_side_property(InsetSide::Right, offset))
                .into_iter()
                .collect(),
            "top" => parse_offset(value)
                .map(|offset| inset_side_property(InsetSide::Top, offset))
                .into_iter()
                .collect(),
            "bottom" => parse_offset(value)
                .map(|offset| inset_side_property(InsetSide::Bottom, offset))
                .into_iter()
                .collect(),
            "inset-block-start" => parse_offset(value)
                .map(|offset| inset_side_property(InsetSide::Top, offset))
                .into_iter()
                .collect(),
            "inset-block-end" => parse_offset(value)
                .map(|offset| inset_side_property(InsetSide::Bottom, offset))
                .into_iter()
                .collect(),
            "inset-inline-start" => parse_offset(value)
                .map(|offset| inset_side_property(InsetSide::Left, offset))
                .into_iter()
                .collect(),
            "inset-inline-end" => parse_offset(value)
                .map(|offset| inset_side_property(InsetSide::Right, offset))
                .into_iter()
                .collect(),
            "inset" => parse_inset_shorthand(value),
            "inset-block" => parse_logical_inset_shorthand(value, InsetAxis::Block),
            "inset-inline" => parse_logical_inset_shorthand(value, InsetAxis::Inline),
            "font-size" => {
                let value = trim_css_whitespace(value);
                if value.eq_ignore_ascii_case("initial") {
                    vec![Property::FontSize(FontSizeValue::AbsoluteKeyword(
                        AbsoluteFontSizeKeyword::Medium,
                    ))]
                } else if value.eq_ignore_ascii_case("inherit")
                    || value.eq_ignore_ascii_case("unset")
                {
                    vec![Property::FontSizeInherit]
                } else {
                    parse_font_size(value)
                        .map(Property::FontSize)
                        .into_iter()
                        .collect()
                }
            }
            "line-height" => {
                let value = trim_css_whitespace(value);
                if value.eq_ignore_ascii_case("initial") {
                    vec![Property::LineHeight(LineHeightValue::Normal)]
                } else if value.eq_ignore_ascii_case("inherit")
                    || value.eq_ignore_ascii_case("unset")
                {
                    vec![Property::LineHeightInherit]
                } else {
                    parse_line_height(value)
                        .map(Property::LineHeight)
                        .into_iter()
                        .collect()
                }
            }
            "font-weight" => {
                let value = trim_css_whitespace(value);
                if value.eq_ignore_ascii_case("initial") {
                    vec![Property::FontWeight(FontWeightValue::Number(400))]
                } else if value.eq_ignore_ascii_case("inherit")
                    || value.eq_ignore_ascii_case("unset")
                {
                    vec![Property::FontWeightInherit]
                } else {
                    parse_font_weight(value)
                        .map(Property::FontWeight)
                        .into_iter()
                        .collect()
                }
            }
            "font-style" => {
                let value = trim_css_whitespace(value);
                if value.eq_ignore_ascii_case("initial") {
                    Some(Property::Italic(false))
                } else if value.eq_ignore_ascii_case("inherit")
                    || value.eq_ignore_ascii_case("unset")
                {
                    Some(Property::ItalicInherit)
                } else {
                    match value.to_ascii_lowercase().as_str() {
                        "normal" => Some(Property::Italic(false)),
                        "italic" | "oblique" => Some(Property::Italic(true)),
                        _ => None,
                    }
                }
            }
            .into_iter()
            .collect(),
            "width" => parse_length_percentage_or_auto_for_viewport(value, viewport)
                .map(Property::Width)
                .into_iter()
                .collect(),
            "height" => parse_length_or_auto_for_viewport(value, viewport)
                .map(Property::Height)
                .into_iter()
                .collect(),
            "min-width" => parse_length_percentage_for_viewport(value, false, viewport)
                .map(Property::MinWidth)
                .into_iter()
                .collect(),
            "max-width" => parse_max_length_percentage_for_viewport(value, viewport)
                .map(Property::MaxWidth)
                .into_iter()
                .collect(),
            "min-height" => parse_sizing_length(value, false, viewport)
                .map(Property::MinHeight)
                .into_iter()
                .collect(),
            "max-height" => parse_max_length_for_viewport(value, viewport)
                .map(Property::MaxHeight)
                .into_iter()
                .collect(),
            "margin" => parse_box_shorthand(value, true),
            "padding" => parse_box_shorthand(value, false),
            "margin-top" => parse_length(value, true)
                .map(|value| Property::MarginTop(SpacingLength::Absolute(value)))
                .or_else(|| parse_spacing_rem(value, true).map(Property::MarginTop))
                .or_else(|| parse_spacing_em(value, true).map(Property::MarginTop))
                .into_iter()
                .collect(),
            "margin-right" => parse_length(value, true)
                .map(|value| Property::MarginRight(SpacingLength::Absolute(value)))
                .or_else(|| parse_spacing_rem(value, true).map(Property::MarginRight))
                .or_else(|| parse_spacing_em(value, true).map(Property::MarginRight))
                .into_iter()
                .collect(),
            "margin-bottom" => parse_length(value, true)
                .map(|value| Property::MarginBottom(SpacingLength::Absolute(value)))
                .or_else(|| parse_spacing_rem(value, true).map(Property::MarginBottom))
                .or_else(|| parse_spacing_em(value, true).map(Property::MarginBottom))
                .into_iter()
                .collect(),
            "margin-left" => parse_length(value, true)
                .map(|value| Property::MarginLeft(SpacingLength::Absolute(value)))
                .or_else(|| parse_spacing_rem(value, true).map(Property::MarginLeft))
                .or_else(|| parse_spacing_em(value, true).map(Property::MarginLeft))
                .into_iter()
                .collect(),
            "padding-top" => parse_length(value, false)
                .map(|value| Property::PaddingTop(SpacingLength::Absolute(value)))
                .or_else(|| parse_spacing_rem(value, false).map(Property::PaddingTop))
                .or_else(|| parse_spacing_em(value, false).map(Property::PaddingTop))
                .into_iter()
                .collect(),
            "padding-right" => parse_length(value, false)
                .map(|value| Property::PaddingRight(SpacingLength::Absolute(value)))
                .or_else(|| parse_spacing_rem(value, false).map(Property::PaddingRight))
                .or_else(|| parse_spacing_em(value, false).map(Property::PaddingRight))
                .into_iter()
                .collect(),
            "padding-bottom" => parse_length(value, false)
                .map(|value| Property::PaddingBottom(SpacingLength::Absolute(value)))
                .or_else(|| parse_spacing_rem(value, false).map(Property::PaddingBottom))
                .or_else(|| parse_spacing_em(value, false).map(Property::PaddingBottom))
                .into_iter()
                .collect(),
            "padding-left" => parse_length(value, false)
                .map(|value| Property::PaddingLeft(SpacingLength::Absolute(value)))
                .or_else(|| parse_spacing_rem(value, false).map(Property::PaddingLeft))
                .or_else(|| parse_spacing_em(value, false).map(Property::PaddingLeft))
                .into_iter()
                .collect(),
            _ => Vec::new(),
        };
        declarations.extend(parsed.into_iter().map(|property| Declaration {
            property,
            important,
        }));
    }
    declarations
}

fn parse_flex_shorthand(source: &str) -> Option<Property> {
    let source = trim_css_whitespace(source);
    if source.eq_ignore_ascii_case("inherit") {
        return Some(Property::FlexShorthandInherit);
    }
    if source.eq_ignore_ascii_case("unset") {
        return Some(Property::FlexShorthand {
            grow: 0.0,
            shrink: 1.0,
            basis: FlexBasis::Auto,
        });
    }
    let keywords = if source.eq_ignore_ascii_case("initial") {
        Some((0.0, 1.0, FlexBasis::Auto))
    } else if source.eq_ignore_ascii_case("none") {
        Some((0.0, 0.0, FlexBasis::Auto))
    } else if source.eq_ignore_ascii_case("auto") {
        Some((1.0, 1.0, FlexBasis::Auto))
    } else {
        None
    };
    if let Some((grow, shrink, basis)) = keywords {
        return Some(Property::FlexShorthand {
            grow,
            shrink,
            basis,
        });
    }

    let values = source
        .split(is_css_whitespace)
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>();
    if !(1..=3).contains(&values.len()) {
        return None;
    }

    let mut grow = None;
    let mut shrink = None;
    let mut basis = None;
    for value in values.iter().copied() {
        if let Some(factor) = parse_css_number(value)
            .filter(|factor| factor.is_finite() && *factor >= 0.0 && *factor <= f64::from(f32::MAX))
        {
            if grow.is_none() {
                grow = Some(factor as f32);
            } else if shrink.is_none() {
                shrink = Some(factor as f32);
            } else if values.len() == 3 && basis.is_none() && factor == 0.0 {
                basis = Some(FlexBasis::Length(0.0));
            } else {
                return None;
            }
        } else if basis.is_none() {
            basis = Some(parse_flex_basis(value)?);
        } else {
            return None;
        }
    }

    Some(Property::FlexShorthand {
        grow: grow.unwrap_or(1.0),
        shrink: shrink.unwrap_or(1.0),
        basis: basis.unwrap_or(FlexBasis::Length(0.0)),
    })
}

fn parse_flex_basis(source: &str) -> Option<FlexBasis> {
    if trim_css_whitespace(source).eq_ignore_ascii_case("auto") {
        return Some(FlexBasis::Auto);
    }
    match parse_length_percentage(source, false)? {
        LengthPercentage::Length(value) => Some(FlexBasis::Length(value)),
        LengthPercentage::Percentage(value) => Some(FlexBasis::Percentage(value)),
    }
}

fn parse_text_transform(source: &str) -> Option<Property> {
    let value = trim_css_whitespace(source);
    if value.eq_ignore_ascii_case("initial") || value.eq_ignore_ascii_case("none") {
        return Some(Property::TextTransform(TextTransform::None));
    }
    if value.eq_ignore_ascii_case("inherit") || value.eq_ignore_ascii_case("unset") {
        return Some(Property::TextTransformInherit);
    }

    let mut case = None;
    let mut capitalize = false;
    let mut full_width = false;
    let mut full_size_kana = false;
    let mut keyword_count = 0usize;
    for keyword in split_css_whitespace(value) {
        keyword_count += 1;
        if keyword.eq_ignore_ascii_case("lowercase") {
            if capitalize || case.replace(TextTransformCase::Lowercase).is_some() {
                return None;
            }
        } else if keyword.eq_ignore_ascii_case("uppercase") {
            if capitalize || case.replace(TextTransformCase::Uppercase).is_some() {
                return None;
            }
        } else if keyword.eq_ignore_ascii_case("capitalize") {
            if capitalize || case.is_some() {
                return None;
            }
            capitalize = true;
        } else if keyword.eq_ignore_ascii_case("full-width") {
            if std::mem::replace(&mut full_width, true) {
                return None;
            }
        } else if keyword.eq_ignore_ascii_case("full-size-kana") {
            if std::mem::replace(&mut full_size_kana, true) {
                return None;
            }
        } else {
            return None;
        }
    }
    if keyword_count == 0 {
        return None;
    }

    let components = TextTransformComponents::new_with_capitalize(
        case.unwrap_or_default(),
        capitalize,
        full_width,
        full_size_kana,
    );
    let projection = components.legacy_projection();
    if TextTransformComponents::from_legacy(projection) == components {
        Some(Property::TextTransform(projection))
    } else {
        Some(Property::TextTransformComponents(components))
    }
}

fn parse_flex_flow_shorthand(source: &str) -> Option<Property> {
    let mut values = source
        .split(is_css_whitespace)
        .filter(|value| !value.is_empty());
    let first = values.next()?;
    let second = values.next();
    if values.next().is_some() {
        return None;
    }

    let mut direction = FlexDirection::Row;
    let mut wrap = FlexWrap::NoWrap;
    let mut direction_seen = false;
    let mut wrap_seen = false;
    for value in [Some(first), second].into_iter().flatten() {
        if let Some(parsed) = parse_flex_direction(value) {
            if direction_seen {
                return None;
            }
            direction = parsed;
            direction_seen = true;
        } else if let Some(parsed) = parse_flex_wrap(value) {
            if wrap_seen {
                return None;
            }
            wrap = parsed;
            wrap_seen = true;
        } else {
            return None;
        }
    }

    Some(Property::FlexFlow { direction, wrap })
}

fn parse_justify_content_value(source: &str) -> Option<JustifyContent> {
    let mut values = split_css_whitespace(source);
    let first = values.next()?;
    let second = values.next();
    if values.next().is_some() {
        return None;
    }

    if let Some(position) = second {
        let is_safe = if first.eq_ignore_ascii_case("safe") {
            true
        } else if first.eq_ignore_ascii_case("unsafe") {
            false
        } else {
            return None;
        };
        let position = if position.eq_ignore_ascii_case("center") {
            JustifyContent::Center
        } else if position.eq_ignore_ascii_case("start") {
            JustifyContent::Start
        } else if position.eq_ignore_ascii_case("end") {
            JustifyContent::End
        } else if position.eq_ignore_ascii_case("flex-start") {
            JustifyContent::FlexStart
        } else if position.eq_ignore_ascii_case("flex-end") {
            JustifyContent::FlexEnd
        } else if position.eq_ignore_ascii_case("left") {
            JustifyContent::Left
        } else if position.eq_ignore_ascii_case("right") {
            JustifyContent::Right
        } else {
            return None;
        };
        return match (is_safe, position) {
            (true, JustifyContent::Center) => Some(JustifyContent::SafeCenter),
            (true, JustifyContent::Start) => Some(JustifyContent::SafeStart),
            (true, JustifyContent::End) => Some(JustifyContent::SafeEnd),
            (true, JustifyContent::FlexStart) => Some(JustifyContent::SafeFlexStart),
            (true, JustifyContent::FlexEnd) => Some(JustifyContent::SafeFlexEnd),
            (true, JustifyContent::Left) => Some(JustifyContent::SafeLeft),
            (true, JustifyContent::Right) => Some(JustifyContent::SafeRight),
            (false, JustifyContent::Center) => Some(JustifyContent::UnsafeCenter),
            (false, JustifyContent::Start) => Some(JustifyContent::UnsafeStart),
            (false, JustifyContent::End) => Some(JustifyContent::UnsafeEnd),
            (false, JustifyContent::FlexStart) => Some(JustifyContent::UnsafeFlexStart),
            (false, JustifyContent::FlexEnd) => Some(JustifyContent::UnsafeFlexEnd),
            (false, JustifyContent::Left) => Some(JustifyContent::UnsafeLeft),
            (false, JustifyContent::Right) => Some(JustifyContent::UnsafeRight),
            _ => unreachable!("only positional alignment keywords were parsed"),
        };
    }

    if first.eq_ignore_ascii_case("normal") {
        Some(JustifyContent::Normal)
    } else if first.eq_ignore_ascii_case("flex-start") {
        Some(JustifyContent::FlexStart)
    } else if first.eq_ignore_ascii_case("start") {
        Some(JustifyContent::Start)
    } else if first.eq_ignore_ascii_case("center") {
        Some(JustifyContent::Center)
    } else if first.eq_ignore_ascii_case("flex-end") {
        Some(JustifyContent::FlexEnd)
    } else if first.eq_ignore_ascii_case("left") {
        Some(JustifyContent::Left)
    } else if first.eq_ignore_ascii_case("right") {
        Some(JustifyContent::Right)
    } else if first.eq_ignore_ascii_case("end") {
        Some(JustifyContent::End)
    } else if first.eq_ignore_ascii_case("space-between") {
        Some(JustifyContent::SpaceBetween)
    } else if first.eq_ignore_ascii_case("space-around") {
        Some(JustifyContent::SpaceAround)
    } else if first.eq_ignore_ascii_case("space-evenly") {
        Some(JustifyContent::SpaceEvenly)
    } else {
        None
    }
}

fn parse_flex_direction(source: &str) -> Option<FlexDirection> {
    if source.eq_ignore_ascii_case("row") {
        Some(FlexDirection::Row)
    } else if source.eq_ignore_ascii_case("row-reverse") {
        Some(FlexDirection::RowReverse)
    } else if source.eq_ignore_ascii_case("column") {
        Some(FlexDirection::Column)
    } else if source.eq_ignore_ascii_case("column-reverse") {
        Some(FlexDirection::ColumnReverse)
    } else {
        None
    }
}

fn parse_flex_wrap(source: &str) -> Option<FlexWrap> {
    if source.eq_ignore_ascii_case("nowrap") {
        Some(FlexWrap::NoWrap)
    } else if source.eq_ignore_ascii_case("wrap") {
        Some(FlexWrap::Wrap)
    } else if source.eq_ignore_ascii_case("wrap-reverse") {
        Some(FlexWrap::WrapReverse)
    } else {
        None
    }
}

fn parse_important_annotation(source: &str) -> (&str, bool) {
    let Some((value, annotation)) = source.rsplit_once('!') else {
        return (source, false);
    };
    if trim_css_whitespace(annotation).eq_ignore_ascii_case("important") {
        (trim_css_whitespace(value), true)
    } else {
        (source, false)
    }
}

fn parse_gap_shorthand(source: &str) -> Vec<Property> {
    let Some((row_source, column_source)) = split_gap_shorthand_values(source) else {
        return Vec::new();
    };
    let Some(row_gap) = parse_gap_value(row_source) else {
        return Vec::new();
    };
    let column_gap = match column_source {
        Some(source) => match parse_gap_value(source) {
            Some(value) => value,
            None => return Vec::new(),
        },
        None => row_gap,
    };
    vec![Property::GapShorthand(row_gap, column_gap)]
}

fn split_gap_shorthand_values(source: &str) -> Option<(&str, Option<&str>)> {
    let mut values = [None, None];
    let mut value_count = 0;
    let mut value_start = None;
    let mut parenthesis_depth = 0_u8;

    for (index, character) in source.char_indices() {
        if is_css_whitespace(character) {
            if parenthesis_depth == 0 {
                if let Some(start) = value_start.take() {
                    if value_count == values.len() {
                        return None;
                    }
                    values[value_count] = Some(&source[start..index]);
                    value_count += 1;
                }
            }
            continue;
        }

        value_start.get_or_insert(index);
        match character {
            '(' => {
                parenthesis_depth = parenthesis_depth.checked_add(1)?;
                if parenthesis_depth > 1 {
                    return None;
                }
            }
            ')' => parenthesis_depth = parenthesis_depth.checked_sub(1)?,
            _ => {}
        }
    }

    if parenthesis_depth != 0 {
        return None;
    }
    if let Some(start) = value_start {
        if value_count == values.len() {
            return None;
        }
        values[value_count] = Some(&source[start..]);
        value_count += 1;
    }

    match value_count {
        1 => Some((values[0]?, None)),
        2 => Some((values[0]?, values[1])),
        _ => None,
    }
}

fn parse_gap_value(source: &str) -> Option<GapValue> {
    if source.eq_ignore_ascii_case("normal") {
        return Some(GapValue::Length(0.0));
    }

    if let Some(value) = parse_length_percentage(source, false) {
        return Some(match value {
            LengthPercentage::Length(value) => GapValue::Length(value),
            LengthPercentage::Percentage(value) => GapValue::Percentage(value),
        });
    }

    if has_calc_prefix(source) {
        return parse_relative_length_calculation(source).map(GapValue::Calculation);
    }

    match parse_spacing_rem(source, false).or_else(|| parse_spacing_em(source, false))? {
        SpacingLength::Em(value) => Some(GapValue::Em(value)),
        SpacingLength::Rem(value) => Some(GapValue::Rem(value)),
        SpacingLength::Absolute(_) => None,
    }
}

fn parse_relative_length_calculation(source: &str) -> Option<RelativeLengthCalculation> {
    parse_length_calc_terms(
        source,
        parse_relative_length_calculation_term,
        RelativeLengthCalculation::combine,
    )
}

fn parse_relative_length_calculation_term(source: &str) -> Option<RelativeLengthCalculation> {
    if let Some(absolute_px) = parse_absolute_length_calc_term(source) {
        return Some(RelativeLengthCalculation {
            absolute_px,
            element_font_scale: 0.0,
            root_font_scale: 0.0,
        });
    }

    for (unit, is_root_relative) in [("rem", true), ("em", false)] {
        if source
            .get(source.len().checked_sub(unit.len())?..)
            .is_some_and(|suffix| suffix.eq_ignore_ascii_case(unit))
        {
            let number_end = source.len().checked_sub(unit.len())?;
            let number_source = source.get(..number_end)?;
            let number = parse_css_number(number_source)?;
            if !number.is_finite() || (number == 0.0 && has_nonzero_significand(number_source)) {
                return None;
            }
            return Some(RelativeLengthCalculation {
                absolute_px: 0.0,
                element_font_scale: if is_root_relative { 0.0 } else { number },
                root_font_scale: if is_root_relative { number } else { 0.0 },
            });
        }
    }

    None
}

#[derive(Clone, Copy)]
enum InsetSide {
    Top,
    Right,
    Bottom,
    Left,
}

#[derive(Clone, Copy)]
enum InsetOffset {
    Auto,
    Length(f32),
    Percentage(f32),
}

fn parse_offset(value: &str) -> Option<InsetOffset> {
    if value.eq_ignore_ascii_case("auto") {
        Some(InsetOffset::Auto)
    } else if let Some(value) = value.strip_suffix('%') {
        let percentage = value.parse::<f32>().ok()?;
        percentage
            .is_finite()
            .then_some(InsetOffset::Percentage(percentage))
    } else {
        parse_length(value, true).map(InsetOffset::Length)
    }
}

fn inset_side_property(side: InsetSide, offset: InsetOffset) -> Property {
    match (side, offset) {
        (InsetSide::Top, InsetOffset::Auto) => Property::Top(None),
        (InsetSide::Right, InsetOffset::Auto) => Property::Right(None),
        (InsetSide::Bottom, InsetOffset::Auto) => Property::Bottom(None),
        (InsetSide::Left, InsetOffset::Auto) => Property::Left(None),
        (InsetSide::Top, InsetOffset::Length(value)) => Property::Top(Some(value)),
        (InsetSide::Right, InsetOffset::Length(value)) => Property::Right(Some(value)),
        (InsetSide::Bottom, InsetOffset::Length(value)) => Property::Bottom(Some(value)),
        (InsetSide::Left, InsetOffset::Length(value)) => Property::Left(Some(value)),
        (InsetSide::Top, InsetOffset::Percentage(value)) => Property::TopPercentage(value),
        (InsetSide::Right, InsetOffset::Percentage(value)) => Property::RightPercentage(value),
        (InsetSide::Bottom, InsetOffset::Percentage(value)) => Property::BottomPercentage(value),
        (InsetSide::Left, InsetOffset::Percentage(value)) => Property::LeftPercentage(value),
    }
}

fn parse_max_length_for_viewport(
    source: &str,
    viewport: Option<MediaViewport>,
) -> Option<Option<f32>> {
    if source.eq_ignore_ascii_case("none") {
        Some(None)
    } else {
        parse_sizing_length(source, false, viewport).map(Some)
    }
}

fn parse_length_or_auto_for_viewport(
    source: &str,
    viewport: Option<MediaViewport>,
) -> Option<Option<f32>> {
    if source.eq_ignore_ascii_case("auto") {
        Some(None)
    } else {
        parse_sizing_length(source, false, viewport).map(Some)
    }
}

fn parse_length_percentage_or_auto_for_viewport(
    source: &str,
    viewport: Option<MediaViewport>,
) -> Option<Option<LengthPercentage>> {
    if source.eq_ignore_ascii_case("auto") {
        Some(None)
    } else {
        parse_length_percentage_for_viewport(source, false, viewport).map(Some)
    }
}

fn parse_max_length_percentage_for_viewport(
    source: &str,
    viewport: Option<MediaViewport>,
) -> Option<Option<LengthPercentage>> {
    if source.eq_ignore_ascii_case("none") {
        Some(None)
    } else {
        parse_length_percentage_for_viewport(source, false, viewport).map(Some)
    }
}

fn parse_length_percentage_for_viewport(
    source: &str,
    allow_negative: bool,
    viewport: Option<MediaViewport>,
) -> Option<LengthPercentage> {
    let source = trim_css_whitespace(source);
    if let Some(number) = source.strip_suffix('%') {
        let value = number.parse::<f32>().ok()?;
        return (value.is_finite() && (allow_negative || value >= 0.0))
            .then_some(LengthPercentage::Percentage(value));
    }
    parse_sizing_length(source, allow_negative, viewport).map(LengthPercentage::Length)
}

fn parse_sizing_length(
    source: &str,
    allow_negative: bool,
    viewport: Option<MediaViewport>,
) -> Option<f32> {
    let source = trim_css_whitespace(source);
    if has_calc_prefix(source) {
        let px_value = parse_length_calc(source, |term| {
            parse_absolute_length_calc_term(term)
                .or_else(|| parse_viewport_calc_term(term, viewport))
        })?;
        if !px_value.is_finite() || (!allow_negative && px_value < 0.0) {
            return None;
        }
        let value = px_value as f32;
        return (value.is_finite() && (allow_negative || value >= 0.0)).then_some(value);
    }

    let unit = ["vmin", "vmax", "vw", "vh"].into_iter().find(|unit| {
        source.len() >= unit.len()
            && source
                .get(source.len() - unit.len()..)
                .is_some_and(|suffix| suffix.eq_ignore_ascii_case(unit))
    });
    let Some(unit) = unit else {
        return parse_length(source, allow_negative);
    };
    let basis_px = viewport_percentage_basis_px(unit, viewport)?;
    let number_end = source.len().checked_sub(unit.len())?;
    let number_source = source.get(..number_end)?;
    let number = parse_css_number(number_source)?;
    if !allow_negative && has_negative_nonzero_significand(number_source) {
        return None;
    }
    let value = number * basis_px / 100.0;
    if !value.is_finite() {
        return None;
    }
    let value = value as f32;
    (value.is_finite() && (allow_negative || value >= 0.0)).then_some(value)
}

fn viewport_percentage_basis_px(unit: &str, viewport: Option<MediaViewport>) -> Option<f64> {
    let viewport = viewport?;
    let width_px = f64::from(viewport.width_px);
    let height_px = f64::from(viewport.height_px);
    let width_is_valid = width_px.is_finite() && width_px >= 0.0;
    let height_is_valid = height_px.is_finite() && height_px >= 0.0;
    let basis_px = match unit {
        "vw" if width_is_valid => width_px,
        "vh" if height_is_valid => height_px,
        "vmin" if width_is_valid && height_is_valid => width_px.min(height_px),
        "vmax" if width_is_valid && height_is_valid => width_px.max(height_px),
        _ => return None,
    };
    basis_px.is_finite().then_some(basis_px)
}

fn parse_viewport_calc_term(source: &str, viewport: Option<MediaViewport>) -> Option<f64> {
    let unit = ["vmin", "vmax", "vw", "vh"].into_iter().find(|unit| {
        source.len() >= unit.len()
            && source
                .get(source.len() - unit.len()..)
                .is_some_and(|suffix| suffix.eq_ignore_ascii_case(unit))
    })?;
    let basis_px = viewport_percentage_basis_px(unit, viewport)?;
    let number_end = source.len().checked_sub(unit.len())?;
    let number_source = source.get(..number_end)?;
    let number = parse_css_number(number_source)?;
    if !number.is_finite() || (number == 0.0 && has_nonzero_significand(number_source)) {
        return None;
    }
    let value = number * basis_px / 100.0;
    value.is_finite().then_some(value)
}

fn parse_length_percentage(source: &str, allow_negative: bool) -> Option<LengthPercentage> {
    let source = trim_css_whitespace(source);
    if let Some(number) = source.strip_suffix('%') {
        let value = number.parse::<f32>().ok()?;
        return (value.is_finite() && (allow_negative || value >= 0.0))
            .then_some(LengthPercentage::Percentage(value));
    }
    parse_length(source, allow_negative).map(LengthPercentage::Length)
}

fn parse_text_indent_value(source: &str) -> Option<TextIndentValue> {
    let source = trim_css_whitespace(source);
    let bytes = source.as_bytes();
    let mut index = 0;
    let mut value = None;
    let mut each_line = false;
    let mut hanging = false;

    while index < bytes.len() {
        while index < bytes.len() && is_css_whitespace_byte(bytes[index]) {
            index += 1;
        }
        if index == bytes.len() {
            break;
        }

        let start = index;
        let mut depth = 0usize;
        while index < bytes.len() {
            match bytes[index] {
                b'(' => depth = depth.checked_add(1)?,
                b')' => {
                    depth = depth.checked_sub(1)?;
                }
                byte if depth == 0 && is_css_whitespace_byte(byte) => break,
                _ => {}
            }
            index += source.get(index..)?.chars().next()?.len_utf8();
        }
        if depth != 0 {
            return None;
        }

        let component = source.get(start..index)?;
        if component.eq_ignore_ascii_case("each-line") {
            if each_line {
                return None;
            }
            each_line = true;
        } else if component.eq_ignore_ascii_case("hanging") {
            if hanging {
                return None;
            }
            hanging = true;
        } else if value.replace(component).is_some() {
            return None;
        }
    }

    Some(TextIndentValue {
        value: parse_text_indent_length(value?)?,
        each_line,
        hanging,
    })
}

fn parse_text_indent_length(source: &str) -> Option<TextIndentLength> {
    if let Some(number) = source.strip_suffix('%') {
        let value = number.parse::<f32>().ok()?;
        return value
            .is_finite()
            .then_some(TextIndentLength::Percentage(value));
    }
    if has_calc_prefix(source) {
        return parse_length_calc_terms(
            source,
            parse_text_indent_calculation_term,
            TextIndentCalculation::combine,
        )
        .map(TextIndentLength::Calculation);
    }
    parse_length(source, true)
        .map(TextIndentLength::Length)
        .or_else(|| match parse_spacing_rem(source, true) {
            Some(SpacingLength::Rem(value)) => Some(TextIndentLength::Rem(value)),
            _ => None,
        })
        .or_else(|| match parse_spacing_em(source, true) {
            Some(SpacingLength::Em(value)) => Some(TextIndentLength::Em(value)),
            _ => None,
        })
}

fn parse_text_indent_calculation_term(source: &str) -> Option<TextIndentCalculation> {
    if let Some(number_source) = source.strip_suffix('%') {
        let percentage = parse_css_number(number_source)?;
        if !percentage.is_finite() || (percentage == 0.0 && has_nonzero_significand(number_source))
        {
            return None;
        }
        return Some(TextIndentCalculation {
            length: RelativeLengthCalculation {
                absolute_px: 0.0,
                element_font_scale: 0.0,
                root_font_scale: 0.0,
            },
            percentage,
        });
    }

    parse_relative_length_calculation_term(source).map(|length| TextIndentCalculation {
        length,
        percentage: 0.0,
    })
}

fn parse_object_position(source: &str) -> Option<ObjectPosition> {
    let mut components = source.split_ascii_whitespace();
    let first_source = components.next()?;
    let second_source = components.next();
    let third_source = components.next();
    if let Some(third_source) = third_source {
        let fourth_source = components.next()?;
        if components.next().is_some() {
            return None;
        }
        return parse_four_value_object_position(
            first_source,
            second_source?,
            third_source,
            fourth_source,
        );
    }

    let first = parse_object_position_component(first_source)?;
    let Some(second_source) = second_source else {
        return Some(match first {
            ObjectPositionComponent::Position(value) => {
                ObjectPosition::from_components(value, LengthPercentage::Percentage(50.0))
            }
            ObjectPositionComponent::Horizontal(value) => ObjectPosition::from_components(
                LengthPercentage::Percentage(value),
                LengthPercentage::Percentage(50.0),
            ),
            ObjectPositionComponent::Vertical(value) => ObjectPosition::from_components(
                LengthPercentage::Percentage(50.0),
                LengthPercentage::Percentage(value),
            ),
            ObjectPositionComponent::Center => ObjectPosition::CENTER,
        });
    };
    let second = parse_object_position_component(second_source)?;
    let (horizontal, vertical) = match (first, second) {
        (
            ObjectPositionComponent::Position(horizontal),
            ObjectPositionComponent::Position(vertical),
        ) => (horizontal, vertical),
        (
            ObjectPositionComponent::Horizontal(horizontal),
            ObjectPositionComponent::Position(vertical),
        ) => (LengthPercentage::Percentage(horizontal), vertical),
        (
            ObjectPositionComponent::Position(horizontal),
            ObjectPositionComponent::Vertical(vertical),
        ) => (horizontal, LengthPercentage::Percentage(vertical)),
        (ObjectPositionComponent::Center, ObjectPositionComponent::Position(vertical)) => {
            (LengthPercentage::Percentage(50.0), vertical)
        }
        (ObjectPositionComponent::Position(horizontal), ObjectPositionComponent::Center) => {
            (horizontal, LengthPercentage::Percentage(50.0))
        }
        (
            ObjectPositionComponent::Horizontal(horizontal),
            ObjectPositionComponent::Vertical(vertical),
        )
        | (
            ObjectPositionComponent::Vertical(vertical),
            ObjectPositionComponent::Horizontal(horizontal),
        ) => (
            LengthPercentage::Percentage(horizontal),
            LengthPercentage::Percentage(vertical),
        ),
        (ObjectPositionComponent::Horizontal(horizontal), ObjectPositionComponent::Center)
        | (ObjectPositionComponent::Center, ObjectPositionComponent::Horizontal(horizontal)) => (
            LengthPercentage::Percentage(horizontal),
            LengthPercentage::Percentage(50.0),
        ),
        (ObjectPositionComponent::Vertical(vertical), ObjectPositionComponent::Center)
        | (ObjectPositionComponent::Center, ObjectPositionComponent::Vertical(vertical)) => (
            LengthPercentage::Percentage(50.0),
            LengthPercentage::Percentage(vertical),
        ),
        (ObjectPositionComponent::Center, ObjectPositionComponent::Center) => (
            LengthPercentage::Percentage(50.0),
            LengthPercentage::Percentage(50.0),
        ),
        _ => return None,
    };
    Some(ObjectPosition::from_components(horizontal, vertical))
}

fn parse_four_value_object_position(
    first: &str,
    second: &str,
    third: &str,
    fourth: &str,
) -> Option<ObjectPosition> {
    let first = parse_object_position_component(first)?;
    let second = parse_object_position_component(second)?;
    let third = parse_object_position_component(third)?;
    let fourth = parse_object_position_component(fourth)?;
    let (horizontal_edge, horizontal_offset, vertical_edge, vertical_offset) =
        match (first, second, third, fourth) {
            (
                ObjectPositionComponent::Horizontal(horizontal_edge),
                ObjectPositionComponent::Position(horizontal_offset),
                ObjectPositionComponent::Vertical(vertical_edge),
                ObjectPositionComponent::Position(vertical_offset),
            ) => (
                horizontal_edge,
                horizontal_offset,
                vertical_edge,
                vertical_offset,
            ),
            (
                ObjectPositionComponent::Vertical(vertical_edge),
                ObjectPositionComponent::Position(vertical_offset),
                ObjectPositionComponent::Horizontal(horizontal_edge),
                ObjectPositionComponent::Position(horizontal_offset),
            ) => (
                horizontal_edge,
                horizontal_offset,
                vertical_edge,
                vertical_offset,
            ),
            _ => return None,
        };
    Some(ObjectPosition::from_edge_positions(
        horizontal_offset,
        vertical_offset,
        horizontal_edge == 100.0,
        vertical_edge == 100.0,
    ))
}

#[derive(Clone, Copy)]
enum ObjectPositionComponent {
    Position(LengthPercentage),
    Horizontal(f32),
    Vertical(f32),
    Center,
}

fn parse_object_position_component(source: &str) -> Option<ObjectPositionComponent> {
    if source.eq_ignore_ascii_case("left") {
        return Some(ObjectPositionComponent::Horizontal(0.0));
    }
    if source.eq_ignore_ascii_case("right") {
        return Some(ObjectPositionComponent::Horizontal(100.0));
    }
    if source.eq_ignore_ascii_case("top") {
        return Some(ObjectPositionComponent::Vertical(0.0));
    }
    if source.eq_ignore_ascii_case("bottom") {
        return Some(ObjectPositionComponent::Vertical(100.0));
    }
    if source.eq_ignore_ascii_case("center") {
        return Some(ObjectPositionComponent::Center);
    }
    if has_calc_prefix(source) {
        return None;
    }
    parse_length_percentage(source, true).map(ObjectPositionComponent::Position)
}

fn parse_box_shorthand(source: &str, margin: bool) -> Vec<Property> {
    let values = source
        .split_ascii_whitespace()
        .map(|value| {
            parse_length(value, margin)
                .map(SpacingLength::Absolute)
                .or_else(|| parse_spacing_rem(value, margin))
                .or_else(|| parse_spacing_em(value, margin))
        })
        .collect::<Option<Vec<_>>>();
    let Some(values) = values.filter(|values| (1..=4).contains(&values.len())) else {
        return Vec::new();
    };
    let [top, right, bottom, left] = match values.as_slice() {
        [all] => [*all, *all, *all, *all],
        [vertical, horizontal] => [*vertical, *horizontal, *vertical, *horizontal],
        [top, horizontal, bottom] => [*top, *horizontal, *bottom, *horizontal],
        [top, right, bottom, left] => [*top, *right, *bottom, *left],
        _ => return Vec::new(),
    };

    if margin {
        vec![
            Property::MarginTop(top),
            Property::MarginRight(right),
            Property::MarginBottom(bottom),
            Property::MarginLeft(left),
        ]
    } else {
        vec![
            Property::PaddingTop(top),
            Property::PaddingRight(right),
            Property::PaddingBottom(bottom),
            Property::PaddingLeft(left),
        ]
    }
}

fn parse_inset_shorthand(source: &str) -> Vec<Property> {
    let mut components = [""; 5];
    let Some(count) = split_top_level_components(source, &mut components) else {
        return Vec::new();
    };
    if !(1..=4).contains(&count) {
        return Vec::new();
    }
    let mut values = [InsetOffset::Auto; 4];
    for (index, component) in components.iter().take(count).enumerate() {
        let Some(value) = parse_offset(component) else {
            return Vec::new();
        };
        values[index] = value;
    }
    let [top, right, bottom, left] = match count {
        1 => [values[0]; 4],
        2 => [values[0], values[1], values[0], values[1]],
        3 => [values[0], values[1], values[2], values[1]],
        4 => values,
        _ => return Vec::new(),
    };
    vec![
        inset_side_property(InsetSide::Top, top),
        inset_side_property(InsetSide::Right, right),
        inset_side_property(InsetSide::Bottom, bottom),
        inset_side_property(InsetSide::Left, left),
    ]
}

#[derive(Clone, Copy)]
enum InsetAxis {
    Block,
    Inline,
}

fn parse_logical_inset_shorthand(source: &str, axis: InsetAxis) -> Vec<Property> {
    let mut components = [""; 3];
    let Some(count) = split_top_level_components(source, &mut components) else {
        return Vec::new();
    };
    if !(1..=2).contains(&count) {
        return Vec::new();
    }
    let Some(start) = parse_offset(components[0]) else {
        return Vec::new();
    };
    let end = if count == 2 {
        let Some(end) = parse_offset(components[1]) else {
            return Vec::new();
        };
        end
    } else {
        start
    };
    match axis {
        InsetAxis::Block => vec![
            inset_side_property(InsetSide::Top, start),
            inset_side_property(InsetSide::Bottom, end),
        ],
        InsetAxis::Inline => vec![
            inset_side_property(InsetSide::Left, start),
            inset_side_property(InsetSide::Right, end),
        ],
    }
}

fn parse_border_radius(source: &str) -> Option<[RadiusPairValue; 4]> {
    let (horizontal_source, vertical_source) = split_border_radius_axes(source)?;
    let horizontal = parse_border_radius_axis(horizontal_source)?;
    let vertical = match vertical_source {
        Some(source) => parse_border_radius_axis(source)?,
        None => horizontal,
    };
    Some(std::array::from_fn(|index| {
        RadiusPairValue::new(horizontal[index], vertical[index])
    }))
}

fn split_border_radius_axes(source: &str) -> Option<(&str, Option<&str>)> {
    let mut slash_index = None;
    let mut parenthesis_depth = 0_u8;
    for (index, character) in source.char_indices() {
        match character {
            '(' => {
                parenthesis_depth = parenthesis_depth.checked_add(1)?;
                if parenthesis_depth > 1 {
                    return None;
                }
            }
            ')' => parenthesis_depth = parenthesis_depth.checked_sub(1)?,
            '/' if parenthesis_depth == 0 && slash_index.is_some() => return None,
            '/' if parenthesis_depth == 0 => slash_index = Some(index),
            _ => {}
        }
    }
    if parenthesis_depth != 0 {
        return None;
    }

    match slash_index {
        Some(index) => Some((source.get(..index)?, Some(source.get(index + 1..)?))),
        None => Some((source, None)),
    }
}

fn split_border_radius_components(
    source: &str,
    max_values: usize,
) -> Option<([Option<&str>; 4], usize)> {
    if !(1..=4).contains(&max_values) {
        return None;
    }

    let mut values = [None; 4];
    let mut value_count = 0;
    let mut value_start = None;
    let mut parenthesis_depth = 0_u8;
    for (index, character) in source.char_indices() {
        if is_css_whitespace(character) {
            if parenthesis_depth == 0 {
                if let Some(start) = value_start.take() {
                    if value_count == max_values {
                        return None;
                    }
                    values[value_count] = Some(&source[start..index]);
                    value_count += 1;
                }
            }
            continue;
        }

        value_start.get_or_insert(index);
        match character {
            '(' => {
                parenthesis_depth = parenthesis_depth.checked_add(1)?;
                if parenthesis_depth > 1 {
                    return None;
                }
            }
            ')' => parenthesis_depth = parenthesis_depth.checked_sub(1)?,
            _ => {}
        }
    }

    if parenthesis_depth != 0 {
        return None;
    }
    if let Some(start) = value_start {
        if value_count == max_values {
            return None;
        }
        values[value_count] = Some(&source[start..]);
        value_count += 1;
    }
    Some((values, value_count))
}

fn parse_border_radius_axis(source: &str) -> Option<[RadiusComponent; 4]> {
    let mut values = [RadiusComponent::Length(0.0); 4];
    let (components, count) = split_border_radius_components(source, 4)?;
    for (index, component) in components.into_iter().take(count).enumerate() {
        values[index] = parse_radius_component(component?)?;
    }
    Some(match count {
        1 => [values[0]; 4],
        2 => [values[0], values[1], values[0], values[1]],
        3 => [values[0], values[1], values[2], values[1]],
        4 => values,
        _ => return None,
    })
}

fn parse_border_corner_radius(source: &str) -> Option<RadiusPairValue> {
    let mut values = [RadiusComponent::Length(0.0); 2];
    let (components, count) = split_border_radius_components(source, 2)?;
    for (index, component) in components.into_iter().take(count).enumerate() {
        values[index] = parse_radius_component(component?)?;
    }
    match count {
        1 => Some(RadiusPairValue::new(values[0], values[0])),
        2 => Some(RadiusPairValue::new(values[0], values[1])),
        _ => None,
    }
}

fn parse_radius_component(source: &str) -> Option<RadiusComponent> {
    if has_calc_prefix(source) {
        if let Some(value) = parse_length_percentage(source, false) {
            return match value {
                LengthPercentage::Length(value) => Some(RadiusComponent::Length(value)),
                LengthPercentage::Percentage(_) => None,
            };
        }
        return parse_relative_length_calculation(source).map(RadiusComponent::Calculation);
    }

    if let Some(value) = parse_length_percentage(source, false) {
        return Some(match value {
            LengthPercentage::Length(value) => RadiusComponent::Length(value),
            LengthPercentage::Percentage(value) => RadiusComponent::Percentage(value),
        });
    }

    match parse_spacing_rem(source, false).or_else(|| parse_spacing_em(source, false))? {
        SpacingLength::Em(value) => Some(RadiusComponent::Em(value)),
        SpacingLength::Rem(value) => Some(RadiusComponent::Rem(value)),
        SpacingLength::Absolute(_) => None,
    }
}

fn parse_border_color(source: &str) -> Option<Option<Color>> {
    parse_color_or_current_color(source)
}

fn parse_color_or_current_color(source: &str) -> Option<Option<Color>> {
    if source.eq_ignore_ascii_case("currentcolor") {
        Some(None)
    } else {
        parse_color(source).map(Some)
    }
}

fn parse_caret_color(source: &str) -> Option<CaretColor> {
    if source.eq_ignore_ascii_case("auto") {
        Some(CaretColor::Auto)
    } else if source.eq_ignore_ascii_case("currentcolor") {
        Some(CaretColor::CurrentColor)
    } else {
        parse_color(source).map(CaretColor::Specified)
    }
}

fn parse_text_decoration_line(source: &str) -> Option<TextDecorationLine> {
    match source.to_ascii_lowercase().as_str() {
        "none" => Some(TextDecorationLine::None),
        "underline" => Some(TextDecorationLine::Underline),
        "overline" => Some(TextDecorationLine::Overline),
        "line-through" => Some(TextDecorationLine::LineThrough),
        _ => None,
    }
}

fn parse_text_decoration_line_list(source: &str) -> Option<TextDecorationLine> {
    let mut bits = 0u8;
    let mut line_seen = false;
    let mut none_seen = false;
    for component in source.split_ascii_whitespace() {
        let line = parse_text_decoration_line(component)?;
        if line == TextDecorationLine::None {
            if line_seen {
                return None;
            }
            line_seen = true;
            none_seen = true;
            continue;
        }
        let line_bits = line as u8;
        if none_seen || bits & line_bits != 0 {
            return None;
        }
        bits |= line_bits;
        line_seen = true;
    }
    line_seen
        .then(|| TextDecorationLine::from_bits(bits))
        .flatten()
}

fn parse_text_decoration_style(source: &str) -> Option<TextDecorationStyle> {
    match source.to_ascii_lowercase().as_str() {
        "solid" => Some(TextDecorationStyle::Solid),
        "double" => Some(TextDecorationStyle::Double),
        _ => None,
    }
}

fn parse_text_decoration_shorthand(source: &str) -> Vec<Property> {
    let mut components = [""; 5];
    let Some(component_count) = split_top_level_components(source, &mut components) else {
        return Vec::new();
    };
    if component_count == 0 {
        return Vec::new();
    }

    let mut line_bits = 0u8;
    let mut line_seen = false;
    let mut none_seen = false;
    let mut style = None;
    let mut color = None;
    let mut color_seen = false;
    for component in components.iter().take(component_count).copied() {
        if let Some(value) = parse_text_decoration_line(component) {
            if value == TextDecorationLine::None {
                if line_seen {
                    return Vec::new();
                }
                line_seen = true;
                none_seen = true;
            } else {
                let value_bits = value as u8;
                if none_seen || line_bits & value_bits != 0 {
                    return Vec::new();
                }
                line_seen = true;
                line_bits |= value_bits;
            }
        } else if let Some(value) = parse_text_decoration_style(component) {
            if style.replace(value).is_some() {
                return Vec::new();
            }
        } else if let Some(value) = parse_color_or_current_color(component) {
            if color_seen {
                return Vec::new();
            }
            color = Some(value);
            color_seen = true;
        } else {
            return Vec::new();
        }
    }
    let Some(line) = TextDecorationLine::from_bits(line_bits) else {
        return Vec::new();
    };
    vec![
        Property::TextDecorationLine(line),
        Property::TextDecorationColor(color.unwrap_or(None)),
        Property::TextDecorationStyle(style.unwrap_or_default()),
    ]
}

fn parse_border_colors(source: &str) -> Option<[Option<Color>; 4]> {
    let mut components = [""; 4];
    let count = split_top_level_components(source, &mut components)?;
    if count == 0 {
        return None;
    }

    let mut values = [None; 4];
    for (index, component) in components.iter().take(count).enumerate() {
        values[index] = parse_border_color(component)?;
    }
    match count {
        1 => Some([values[0]; 4]),
        2 => Some([values[0], values[1], values[0], values[1]]),
        3 => Some([values[0], values[1], values[2], values[1]]),
        4 => Some(values),
        _ => None,
    }
}

fn split_top_level_components<'a, const N: usize>(
    source: &'a str,
    components: &mut [&'a str; N],
) -> Option<usize> {
    let mut component_count = 0;
    let mut component_start = None;
    let mut function_depth = 0_usize;

    for (index, character) in source.char_indices() {
        if function_depth == 0 && matches!(character, ' ' | '\t' | '\n' | '\u{000c}' | '\r') {
            if let Some(start) = component_start.take() {
                *components.get_mut(component_count)? = source.get(start..index)?;
                component_count += 1;
            }
            continue;
        }

        if component_start.is_none() {
            component_start = Some(index);
        }
        match character {
            '(' => function_depth = function_depth.checked_add(1)?,
            ')' => function_depth = function_depth.checked_sub(1)?,
            _ => {}
        }
    }

    if let Some(start) = component_start {
        *components.get_mut(component_count)? = source.get(start..source.len())?;
        component_count += 1;
    }
    (function_depth == 0).then_some(component_count)
}

fn parse_border_style_value(source: &str) -> Option<BorderStyle> {
    if source.eq_ignore_ascii_case("none") {
        Some(BorderStyle::None)
    } else if source.eq_ignore_ascii_case("hidden") {
        Some(BorderStyle::Hidden)
    } else if source.eq_ignore_ascii_case("solid") {
        Some(BorderStyle::Solid)
    } else {
        None
    }
}

fn parse_outline_style_value(source: &str) -> Option<OutlineStyle> {
    if source.eq_ignore_ascii_case("none") {
        Some(OutlineStyle::None)
    } else if source.eq_ignore_ascii_case("solid") {
        Some(OutlineStyle::Solid)
    } else {
        None
    }
}

fn parse_border_styles(source: &str) -> Option<[BorderStyle; 4]> {
    let mut values = [BorderStyle::None; 4];
    let mut count = 0;
    for value in source.split_ascii_whitespace() {
        *values.get_mut(count)? = parse_border_style_value(value)?;
        count += 1;
    }
    match count {
        1 => Some([values[0]; 4]),
        2 => Some([values[0], values[1], values[0], values[1]]),
        3 => Some([values[0], values[1], values[2], values[1]]),
        4 => Some(values),
        _ => None,
    }
}

fn parse_border_width_value(source: &str) -> Option<SpacingLength> {
    let source = trim_css_whitespace(source);
    if source.eq_ignore_ascii_case("thin") {
        Some(SpacingLength::Absolute(1.0))
    } else if source.eq_ignore_ascii_case("medium") {
        Some(SpacingLength::Absolute(3.0))
    } else if source.eq_ignore_ascii_case("thick") {
        Some(SpacingLength::Absolute(5.0))
    } else {
        parse_length(source, false)
            .map(SpacingLength::Absolute)
            .or_else(|| parse_spacing_rem(source, false))
            .or_else(|| parse_spacing_em(source, false))
    }
}

fn parse_outline_width_value(source: &str) -> Option<OutlineLengthValue> {
    if let Some(width) = parse_border_width_value(source) {
        return match width {
            SpacingLength::Absolute(width) if width <= MAX_OUTLINE_WIDTH_PX => {
                Some(OutlineLengthValue::Absolute(width))
            }
            SpacingLength::Em(value) => Some(OutlineLengthValue::Em(value)),
            SpacingLength::Rem(value) => Some(OutlineLengthValue::Rem(value)),
            _ => None,
        };
    }
    parse_relative_length_calculation(source).map(OutlineLengthValue::Calculation)
}

fn parse_outline_offset_value(source: &str) -> Option<OutlineLengthValue> {
    if let Some(offset) = parse_length(source, true) {
        return (offset.abs() <= MAX_OUTLINE_OFFSET_PX)
            .then_some(OutlineLengthValue::Absolute(offset));
    }
    if !has_calc_prefix(source) {
        if let Some(SpacingLength::Rem(value)) = parse_spacing_rem(source, true) {
            return Some(OutlineLengthValue::Rem(value));
        }
        if let Some(SpacingLength::Em(value)) = parse_spacing_em(source, true) {
            return Some(OutlineLengthValue::Em(value));
        }
    }
    parse_relative_length_calculation(source).map(OutlineLengthValue::Calculation)
}

fn parse_outline_shorthand(source: &str) -> Option<OutlineShorthandValue> {
    parse_outline_components(source)
}

fn parse_outline_components(source: &str) -> Option<OutlineShorthandValue> {
    let mut components = [""; 3];
    let component_count = split_top_level_components(source, &mut components)?;
    if component_count == 0 {
        return None;
    }

    let mut width = OutlineLengthValue::Absolute(3.0);
    let mut style = OutlineStyle::None;
    let mut color = None;
    let mut saw_width = false;
    let mut saw_style = false;
    let mut saw_color = false;

    for component in components.iter().take(component_count).copied() {
        if let Some(parsed_width) = parse_outline_width_value(component) {
            if saw_width {
                return None;
            }
            width = parsed_width;
            saw_width = true;
        } else if let Some(parsed_style) = parse_outline_style_value(component) {
            if saw_style {
                return None;
            }
            style = parsed_style;
            saw_style = true;
        } else if let Some(parsed_color) = parse_border_color(component) {
            if saw_color {
                return None;
            }
            color = parsed_color;
            saw_color = true;
        } else {
            return None;
        }
    }

    Some(OutlineShorthandValue {
        width,
        style,
        color,
    })
}

fn parse_border_shorthand(source: &str) -> Option<Vec<Property>> {
    let (width, style, color) = if is_initial_or_unset(source) {
        (SpacingLength::Absolute(3.0), BorderStyle::None, None)
    } else {
        parse_border_components(source)?
    };
    let capacity = if matches!(width, SpacingLength::Absolute(_)) {
        3
    } else {
        6
    };
    let mut properties = Vec::with_capacity(capacity);
    push_border_width_properties(&mut properties, width);
    properties.push(Property::BorderStyles([style; 4]));
    properties.push(Property::BorderColor([color; 4]));
    Some(properties)
}

fn parse_border_side_shorthand(source: &str, side: usize) -> Option<[Property; 3]> {
    let (width, style, color) = if is_initial_or_unset(source) {
        (SpacingLength::Absolute(3.0), BorderStyle::None, None)
    } else {
        parse_border_components(source)?
    };
    match side {
        0 => Some([
            Property::BorderTopWidth(width),
            Property::BorderTopStyle(style),
            Property::BorderTopColor(color),
        ]),
        1 => Some([
            Property::BorderRightWidth(width),
            Property::BorderRightStyle(style),
            Property::BorderRightColor(color),
        ]),
        2 => Some([
            Property::BorderBottomWidth(width),
            Property::BorderBottomStyle(style),
            Property::BorderBottomColor(color),
        ]),
        3 => Some([
            Property::BorderLeftWidth(width),
            Property::BorderLeftStyle(style),
            Property::BorderLeftColor(color),
        ]),
        _ => None,
    }
}

fn is_initial_or_unset(source: &str) -> bool {
    source.eq_ignore_ascii_case("initial") || source.eq_ignore_ascii_case("unset")
}

fn parse_border_components(source: &str) -> Option<(SpacingLength, BorderStyle, Option<Color>)> {
    let mut components = [""; 3];
    let component_count = split_top_level_components(source, &mut components)?;
    if component_count == 0 {
        return None;
    }

    let mut width = SpacingLength::Absolute(3.0);
    let mut style = BorderStyle::None;
    let mut color = None;
    let mut saw_width = false;
    let mut saw_style = false;
    let mut saw_color = false;

    for component in components.iter().take(component_count).copied() {
        if let Some(parsed_width) = parse_border_width_value(component) {
            if saw_width {
                return None;
            }
            width = parsed_width;
            saw_width = true;
        } else if component.eq_ignore_ascii_case("none")
            || component.eq_ignore_ascii_case("hidden")
            || component.eq_ignore_ascii_case("solid")
        {
            if saw_style {
                return None;
            }
            style = if component.eq_ignore_ascii_case("none") {
                BorderStyle::None
            } else if component.eq_ignore_ascii_case("hidden") {
                BorderStyle::Hidden
            } else {
                BorderStyle::Solid
            };
            saw_style = true;
        } else if let Some(parsed_color) = parse_border_color(component) {
            if saw_color {
                return None;
            }
            color = Some(parsed_color);
            saw_color = true;
        } else {
            return None;
        }
    }

    Some((width, style, color.unwrap_or(None)))
}

fn parse_border_widths(source: &str) -> Option<[SpacingLength; 4]> {
    let mut values = [SpacingLength::Absolute(0.0); 4];
    let mut count = 0;
    for value in source.split_ascii_whitespace() {
        let slot = values.get_mut(count)?;
        *slot = parse_border_width_value(value)?;
        count += 1;
    }
    match count {
        1 => values = [values[0]; 4],
        2 => values = [values[0], values[1], values[0], values[1]],
        3 => values = [values[0], values[1], values[2], values[1]],
        4 => {}
        _ => return None,
    }
    Some(values)
}

fn parse_border_width_properties(source: &str) -> Option<Vec<Property>> {
    let widths = parse_border_widths(source)?;
    if let [
        SpacingLength::Absolute(top),
        SpacingLength::Absolute(right),
        SpacingLength::Absolute(bottom),
        SpacingLength::Absolute(left),
    ] = widths
    {
        return Some(vec![Property::BorderWidths([top, right, bottom, left])]);
    }

    let [top, right, bottom, left] = widths;
    Some(vec![
        Property::BorderTopWidth(top),
        Property::BorderRightWidth(right),
        Property::BorderBottomWidth(bottom),
        Property::BorderLeftWidth(left),
    ])
}

fn push_border_width_properties(properties: &mut Vec<Property>, width: SpacingLength) {
    if let SpacingLength::Absolute(width) = width {
        properties.push(Property::BorderWidths([width; 4]));
    } else {
        properties.extend([
            Property::BorderTopWidth(width),
            Property::BorderRightWidth(width),
            Property::BorderBottomWidth(width),
            Property::BorderLeftWidth(width),
        ]);
    }
}

const ABSOLUTE_LENGTH_UNITS: [(&str, f64); 7] = [
    ("px", 1.0),
    ("in", 96.0),
    ("cm", 96.0 / 2.54),
    ("mm", 96.0 / 25.4),
    ("q", 96.0 / 101.6),
    ("pt", 96.0 / 72.0),
    ("pc", 16.0),
];

fn absolute_length_unit(source: &str) -> Option<(&'static str, f64)> {
    ABSOLUTE_LENGTH_UNITS.iter().find_map(|(unit, factor)| {
        source
            .len()
            .checked_sub(unit.len())
            .and_then(|unit_start| source.get(unit_start..))
            .is_some_and(|suffix| suffix.eq_ignore_ascii_case(unit))
            .then_some((*unit, *factor))
    })
}

fn has_negative_nonzero_significand(source: &str) -> bool {
    source.starts_with('-') && has_nonzero_significand(source)
}

fn has_nonzero_significand(source: &str) -> bool {
    let unsigned = source
        .strip_prefix('-')
        .or_else(|| source.strip_prefix('+'))
        .unwrap_or(source);
    let significand_end = unsigned.find(['e', 'E']).unwrap_or(unsigned.len());
    unsigned[..significand_end]
        .bytes()
        .any(|digit| (b'1'..=b'9').contains(&digit))
}

fn has_calc_prefix(source: &str) -> bool {
    source
        .get(..5)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("calc("))
}

fn parse_absolute_length_calc(source: &str) -> Option<f64> {
    parse_length_calc(source, parse_absolute_length_calc_term)
}

fn parse_length_calc(source: &str, mut parse_term: impl FnMut(&str) -> Option<f64>) -> Option<f64> {
    parse_length_calc_terms(source, &mut parse_term, |left, right, subtract| {
        let result = if subtract { left - right } else { left + right };
        result.is_finite().then_some(result)
    })
}

fn parse_length_calc_terms<T: Copy>(
    source: &str,
    mut parse_term: impl FnMut(&str) -> Option<T>,
    mut combine: impl FnMut(T, T, bool) -> Option<T>,
) -> Option<T> {
    if !has_calc_prefix(source) || !source.ends_with(')') {
        return None;
    }
    let expression_end = source.len().checked_sub(1)?;
    let expression = source.get(5..expression_end)?;
    if expression.contains('(') || expression.contains(')') {
        return None;
    }

    let mut terms = expression
        .split(is_css_whitespace)
        .filter(|term| !term.is_empty());
    let mut term_count = 1;
    let mut result = parse_term(terms.next()?)?;
    while let Some(operator) = terms.next() {
        let subtract = match operator {
            "+" => false,
            "-" => true,
            _ => return None,
        };
        let term = parse_term(terms.next()?)?;
        term_count += 1;
        if term_count > 20 {
            return None;
        }
        result = combine(result, term, subtract)?;
    }
    Some(result)
}

fn parse_absolute_length_calc_term(source: &str) -> Option<f64> {
    let (unit, factor) = absolute_length_unit(source)?;
    let number_end = source.len().checked_sub(unit.len())?;
    let number_source = source.get(..number_end)?;
    let number = parse_css_number(number_source)?;
    if !number.is_finite() || (number == 0.0 && has_nonzero_significand(number_source)) {
        return None;
    }
    let px_value = number * factor;
    (px_value.is_finite() && (number == 0.0 || px_value != 0.0)).then_some(px_value)
}

fn parse_length(source: &str, allow_negative: bool) -> Option<f32> {
    let source = trim_css_whitespace(source);
    if has_calc_prefix(source) {
        let px_value = parse_absolute_length_calc(source)?;
        if !px_value.is_finite() || (!allow_negative && px_value < 0.0) {
            return None;
        }
        let value = px_value as f32;
        return (value.is_finite() && (allow_negative || value >= 0.0)).then_some(value);
    }

    let (number, factor, has_unit) = if let Some((unit, factor)) = absolute_length_unit(source) {
        let unit_start = source.len().checked_sub(unit.len())?;
        (source.get(..unit_start)?, factor, true)
    } else {
        (source, 1.0, false)
    };
    let number_value = number.parse::<f64>().ok()?;
    if !allow_negative && has_negative_nonzero_significand(number) {
        return None;
    }
    let px_value = number_value * factor;
    if !px_value.is_finite() {
        return None;
    }
    let value = px_value as f32;
    (value.is_finite() && (has_unit || value == 0.0) && (allow_negative || value >= 0.0))
        .then_some(value)
}

fn parse_spacing_rem(source: &str, allow_negative: bool) -> Option<SpacingLength> {
    let source = trim_css_whitespace(source);
    let unit_start = source.len().checked_sub(3)?;
    if !source
        .get(unit_start..)
        .is_some_and(|unit| unit.eq_ignore_ascii_case("rem"))
    {
        return None;
    }
    let number_source = source.get(..unit_start)?;
    let value = parse_css_number(number_source)?;
    if !value.is_finite() || (!allow_negative && has_negative_nonzero_significand(number_source)) {
        return None;
    }
    let value = value as f32;
    (value.is_finite() && (allow_negative || value >= 0.0)).then_some(SpacingLength::Rem(value))
}

fn parse_spacing_em(source: &str, allow_negative: bool) -> Option<SpacingLength> {
    let source = trim_css_whitespace(source);
    let unit_start = source.len().checked_sub(2)?;
    if !source
        .get(unit_start..)
        .is_some_and(|unit| unit.eq_ignore_ascii_case("em"))
    {
        return None;
    }
    let number_source = source.get(..unit_start)?;
    let value = parse_css_number(number_source)?;
    if !value.is_finite() || (!allow_negative && has_negative_nonzero_significand(number_source)) {
        return None;
    }
    let value = value as f32;
    (value.is_finite() && (allow_negative || value >= 0.0)).then_some(SpacingLength::Em(value))
}

fn parse_word_spacing(source: &str) -> Option<WordSpacingValue> {
    let source = trim_css_whitespace(source);
    if source.eq_ignore_ascii_case("normal") {
        return Some(WordSpacingValue::Normal);
    }
    if has_calc_prefix(source) {
        if let Some(value) = parse_length(source, true) {
            return (value.abs() <= MAX_WORD_SPACING_PX)
                .then_some(WordSpacingValue::Length(SpacingLength::Absolute(value)));
        }
        return parse_relative_length_calculation(source).map(WordSpacingValue::Calculation);
    }
    if let Some(value) = parse_length(source, true) {
        return (value.abs() <= MAX_WORD_SPACING_PX)
            .then_some(WordSpacingValue::Length(SpacingLength::Absolute(value)));
    }
    parse_spacing_rem(source, true)
        .or_else(|| parse_spacing_em(source, true))
        .map(WordSpacingValue::Length)
}

fn parse_letter_spacing(source: &str) -> Option<LetterSpacingValue> {
    let source = trim_css_whitespace(source);
    if source.eq_ignore_ascii_case("normal") {
        return Some(LetterSpacingValue::Normal);
    }
    if has_calc_prefix(source) {
        if let Some(value) =
            parse_length(source, true).filter(|value| value.abs() <= MAX_LETTER_SPACING_PX)
        {
            return Some(LetterSpacingValue::Length(SpacingLength::Absolute(value)));
        }
        return parse_relative_length_calculation(source).map(LetterSpacingValue::Calculation);
    }
    if let Some(value) =
        parse_length(source, true).filter(|value| value.abs() <= MAX_LETTER_SPACING_PX)
    {
        return Some(LetterSpacingValue::Length(SpacingLength::Absolute(value)));
    }
    parse_spacing_rem(source, true)
        .or_else(|| parse_spacing_em(source, true))
        .map(LetterSpacingValue::Length)
}

fn parse_font_size(source: &str) -> Option<FontSizeValue> {
    let source = trim_css_whitespace(source);
    let relative_keyword = if source.eq_ignore_ascii_case("larger") {
        Some(RelativeFontSizeKeyword::Larger)
    } else if source.eq_ignore_ascii_case("smaller") {
        Some(RelativeFontSizeKeyword::Smaller)
    } else {
        None
    };
    if let Some(keyword) = relative_keyword {
        return Some(FontSizeValue::RelativeKeyword(keyword));
    }
    let keyword = if source.eq_ignore_ascii_case("xx-small") {
        Some(AbsoluteFontSizeKeyword::XxSmall)
    } else if source.eq_ignore_ascii_case("x-small") {
        Some(AbsoluteFontSizeKeyword::XSmall)
    } else if source.eq_ignore_ascii_case("small") {
        Some(AbsoluteFontSizeKeyword::Small)
    } else if source.eq_ignore_ascii_case("medium") {
        Some(AbsoluteFontSizeKeyword::Medium)
    } else if source.eq_ignore_ascii_case("large") {
        Some(AbsoluteFontSizeKeyword::Large)
    } else if source.eq_ignore_ascii_case("x-large") {
        Some(AbsoluteFontSizeKeyword::XLarge)
    } else if source.eq_ignore_ascii_case("xx-large") {
        Some(AbsoluteFontSizeKeyword::XxLarge)
    } else {
        None
    };
    if let Some(keyword) = keyword {
        return Some(FontSizeValue::AbsoluteKeyword(keyword));
    }
    if let Some(number) = source.strip_suffix('%') {
        return parse_non_negative_finite_number(number).map(FontSizeValue::Percentage);
    }
    if let Some(unit_start) = source.len().checked_sub(3) {
        if source
            .get(unit_start..)
            .is_some_and(|unit| unit.eq_ignore_ascii_case("rem"))
        {
            return parse_non_negative_finite_number(source.get(..unit_start)?)
                .map(FontSizeValue::Rem);
        }
    }
    if let Some(unit_start) = source.len().checked_sub(2) {
        if source
            .get(unit_start..)
            .is_some_and(|unit| unit.eq_ignore_ascii_case("em"))
        {
            return parse_non_negative_finite_number(source.get(..unit_start)?)
                .map(FontSizeValue::Em);
        }
    }
    parse_length(source, false).map(FontSizeValue::Length)
}

fn parse_non_negative_finite_number(source: &str) -> Option<f32> {
    let value = source.parse::<f32>().ok()?;
    (value.is_finite() && value >= 0.0).then_some(value)
}

fn parse_opacity(source: &str) -> Option<f32> {
    let value = parse_css_number(trim_css_whitespace(source))?;
    value.is_finite().then_some(value.clamp(0.0, 1.0) as f32)
}

fn parse_tab_size(source: &str) -> Option<TabSizeValue> {
    let source = trim_css_whitespace(source);
    if let Ok(value) = source.parse::<f32>() {
        return (value.is_finite() && value >= 0.0).then_some(TabSizeValue::Number(value));
    }
    if has_calc_prefix(source) {
        return parse_relative_length_calculation(source).map(TabSizeValue::Calculation);
    }
    if let Some(value) = parse_length(source, false) {
        return Some(TabSizeValue::Length(value));
    }
    match parse_spacing_rem(source, false).or_else(|| parse_spacing_em(source, false))? {
        SpacingLength::Em(value) => Some(TabSizeValue::Em(value)),
        SpacingLength::Rem(value) => Some(TabSizeValue::Rem(value)),
        SpacingLength::Absolute(_) => None,
    }
}

fn parse_font_weight(source: &str) -> Option<FontWeightValue> {
    match source.to_ascii_lowercase().as_str() {
        "normal" => Some(FontWeightValue::Number(400)),
        "bold" => Some(FontWeightValue::Number(700)),
        "bolder" => Some(FontWeightValue::Bolder),
        "lighter" => Some(FontWeightValue::Lighter),
        _ => {
            let weight = source.parse::<u16>().ok()?;
            ((100..=900).contains(&weight) && weight % 100 == 0)
                .then_some(FontWeightValue::Number(weight))
        }
    }
}

fn parse_line_height(source: &str) -> Option<LineHeightValue> {
    let source = trim_css_whitespace(source);
    if source.eq_ignore_ascii_case("normal") {
        return Some(LineHeightValue::Normal);
    }
    if absolute_length_unit(source).is_some() {
        return parse_length(source, false).map(LineHeightValue::Length);
    }
    if has_calc_prefix(source) {
        return parse_length(source, false)
            .map(LineHeightValue::Length)
            .or_else(|| parse_line_height_calculation(source).map(LineHeightValue::Calculation));
    }
    if let Some(value) = source.strip_suffix('%') {
        return parse_non_negative_finite_number(value).map(LineHeightValue::Percentage);
    }
    if source
        .get(source.len().saturating_sub(3)..)
        .is_some_and(|unit| unit.eq_ignore_ascii_case("rem"))
    {
        return source
            .get(..source.len().saturating_sub(3))
            .and_then(parse_non_negative_finite_number)
            .map(LineHeightValue::Rem);
    }
    if source
        .get(source.len().saturating_sub(2)..)
        .is_some_and(|unit| unit.eq_ignore_ascii_case("em"))
    {
        return source
            .get(..source.len().saturating_sub(2))
            .and_then(parse_non_negative_finite_number)
            .map(LineHeightValue::Em);
    }
    parse_non_negative_finite_number(source).map(LineHeightValue::Number)
}

fn parse_line_height_calculation(source: &str) -> Option<LineHeightCalculation> {
    let calculation = parse_length_calc_terms(
        source,
        parse_line_height_calculation_term,
        LineHeightCalculation::combine,
    )?;
    (calculation.element_font_scale != 0.0
        || calculation.root_font_scale != 0.0
        || calculation.absolute_px >= 0.0)
        .then_some(calculation)
}

fn parse_line_height_calculation_term(source: &str) -> Option<LineHeightCalculation> {
    if let Some(absolute_px) = parse_absolute_length_calc_term(source) {
        return Some(LineHeightCalculation {
            absolute_px,
            element_font_scale: 0.0,
            root_font_scale: 0.0,
        });
    }

    for (unit, is_root_relative) in [("rem", true), ("em", false)] {
        if source
            .get(source.len().checked_sub(unit.len())?..)
            .is_some_and(|suffix| suffix.eq_ignore_ascii_case(unit))
        {
            let number_end = source.len().checked_sub(unit.len())?;
            let number = parse_css_number(source.get(..number_end)?)?;
            if !number.is_finite()
                || (number == 0.0 && has_nonzero_significand(&source[..number_end]))
            {
                return None;
            }
            return Some(LineHeightCalculation {
                absolute_px: 0.0,
                element_font_scale: if is_root_relative { 0.0 } else { number },
                root_font_scale: if is_root_relative { number } else { 0.0 },
            });
        }
    }

    let number_source = source.strip_suffix('%')?;
    let number = parse_css_number(number_source)?;
    if !number.is_finite() || (number == 0.0 && has_nonzero_significand(number_source)) {
        return None;
    }
    let element_font_scale = number / 100.0;
    element_font_scale
        .is_finite()
        .then_some(LineHeightCalculation {
            absolute_px: 0.0,
            element_font_scale,
            root_font_scale: 0.0,
        })
}

fn parse_color(source: &str) -> Option<Color> {
    let source = trim_css_whitespace(source);
    if let Some(arguments) = color_function_arguments(source, "hsla") {
        return parse_hsla_color(arguments);
    }
    if let Some(arguments) = color_function_arguments(source, "hsl") {
        return parse_hsl_color(arguments);
    }
    if let Some(arguments) = color_function_arguments(source, "rgba") {
        return parse_rgba_color(arguments);
    }
    if let Some(arguments) = color_function_arguments(source, "rgb") {
        return parse_rgb_color(arguments);
    }
    if let Some(hex) = source.strip_prefix('#') {
        let bytes = hex.as_bytes();
        let color = match bytes.len() {
            3 => Color::rgb(
                hex_digit(bytes[0])? * 17,
                hex_digit(bytes[1])? * 17,
                hex_digit(bytes[2])? * 17,
            ),
            4 => Color::rgba(
                hex_digit(bytes[0])? * 17,
                hex_digit(bytes[1])? * 17,
                hex_digit(bytes[2])? * 17,
                hex_digit(bytes[3])? * 17,
            ),
            6 => Color::rgb(
                hex_pair(&bytes[0..2])?,
                hex_pair(&bytes[2..4])?,
                hex_pair(&bytes[4..6])?,
            ),
            8 => Color::rgba(
                hex_pair(&bytes[0..2])?,
                hex_pair(&bytes[2..4])?,
                hex_pair(&bytes[4..6])?,
                hex_pair(&bytes[6..8])?,
            ),
            _ => return None,
        };
        return Some(color);
    }

    if source.eq_ignore_ascii_case("transparent") {
        return Some(Color::TRANSPARENT);
    }
    parse_named_color(source)
}

fn parse_background_shorthand(source: &str) -> Option<Option<Color>> {
    let source = trim_css_whitespace(source);
    if ["none", "initial", "unset"]
        .iter()
        .any(|keyword| source.eq_ignore_ascii_case(keyword))
    {
        Some(Some(Color::TRANSPARENT))
    } else {
        parse_color_or_current_color(source)
    }
}

fn parse_scrollbar_width(source: &str) -> Option<ScrollbarWidthValue> {
    let source = trim_css_whitespace(source);
    let value = if source.eq_ignore_ascii_case("inherit") {
        return Some(ScrollbarWidthValue::Inherit);
    } else if ["auto", "initial", "unset", "revert"]
        .iter()
        .any(|keyword| source.eq_ignore_ascii_case(keyword))
    {
        ScrollbarWidth::Auto
    } else if source.eq_ignore_ascii_case("thin") {
        ScrollbarWidth::Thin
    } else if source.eq_ignore_ascii_case("none") {
        ScrollbarWidth::None
    } else {
        return None;
    };
    Some(ScrollbarWidthValue::Value(value))
}

fn parse_scrollbar_color(source: &str) -> Option<ScrollbarColorValue> {
    let source = trim_css_whitespace(source);
    if source.eq_ignore_ascii_case("inherit") || source.eq_ignore_ascii_case("unset") {
        return Some(ScrollbarColorValue::Inherit);
    }
    if ["auto", "initial", "revert"]
        .iter()
        .any(|keyword| source.eq_ignore_ascii_case(keyword))
    {
        return Some(ScrollbarColorValue::Auto);
    }
    let mut components = [""; 3];
    if split_top_level_components(source, &mut components)? != 2 {
        return None;
    }
    Some(ScrollbarColorValue::Explicit {
        thumb: parse_color_or_current_color(components[0])?,
        track: parse_color_or_current_color(components[1])?,
    })
}

const CSS_COLOR_3_NAMED_COLORS: &[(&str, u32)] = &[
    ("aliceblue", 0xf0f8ff),
    ("antiquewhite", 0xfaebd7),
    ("aqua", 0x00ffff),
    ("aquamarine", 0x7fffd4),
    ("azure", 0xf0ffff),
    ("beige", 0xf5f5dc),
    ("bisque", 0xffe4c4),
    ("black", 0x000000),
    ("blanchedalmond", 0xffebcd),
    ("blue", 0x0000ff),
    ("blueviolet", 0x8a2be2),
    ("brown", 0xa52a2a),
    ("burlywood", 0xdeb887),
    ("cadetblue", 0x5f9ea0),
    ("chartreuse", 0x7fff00),
    ("chocolate", 0xd2691e),
    ("coral", 0xff7f50),
    ("cornflowerblue", 0x6495ed),
    ("cornsilk", 0xfff8dc),
    ("crimson", 0xdc143c),
    ("cyan", 0x00ffff),
    ("darkblue", 0x00008b),
    ("darkcyan", 0x008b8b),
    ("darkgoldenrod", 0xb8860b),
    ("darkgray", 0xa9a9a9),
    ("darkgreen", 0x006400),
    ("darkgrey", 0xa9a9a9),
    ("darkkhaki", 0xbdb76b),
    ("darkmagenta", 0x8b008b),
    ("darkolivegreen", 0x556b2f),
    ("darkorange", 0xff8c00),
    ("darkorchid", 0x9932cc),
    ("darkred", 0x8b0000),
    ("darksalmon", 0xe9967a),
    ("darkseagreen", 0x8fbc8f),
    ("darkslateblue", 0x483d8b),
    ("darkslategray", 0x2f4f4f),
    ("darkslategrey", 0x2f4f4f),
    ("darkturquoise", 0x00ced1),
    ("darkviolet", 0x9400d3),
    ("deeppink", 0xff1493),
    ("deepskyblue", 0x00bfff),
    ("dimgray", 0x696969),
    ("dimgrey", 0x696969),
    ("dodgerblue", 0x1e90ff),
    ("firebrick", 0xb22222),
    ("floralwhite", 0xfffaf0),
    ("forestgreen", 0x228b22),
    ("fuchsia", 0xff00ff),
    ("gainsboro", 0xdcdcdc),
    ("ghostwhite", 0xf8f8ff),
    ("gold", 0xffd700),
    ("goldenrod", 0xdaa520),
    ("gray", 0x808080),
    ("green", 0x008000),
    ("greenyellow", 0xadff2f),
    ("grey", 0x808080),
    ("honeydew", 0xf0fff0),
    ("hotpink", 0xff69b4),
    ("indianred", 0xcd5c5c),
    ("indigo", 0x4b0082),
    ("ivory", 0xfffff0),
    ("khaki", 0xf0e68c),
    ("lavender", 0xe6e6fa),
    ("lavenderblush", 0xfff0f5),
    ("lawngreen", 0x7cfc00),
    ("lemonchiffon", 0xfffacd),
    ("lightblue", 0xadd8e6),
    ("lightcoral", 0xf08080),
    ("lightcyan", 0xe0ffff),
    ("lightgoldenrodyellow", 0xfafad2),
    ("lightgray", 0xd3d3d3),
    ("lightgreen", 0x90ee90),
    ("lightgrey", 0xd3d3d3),
    ("lightpink", 0xffb6c1),
    ("lightsalmon", 0xffa07a),
    ("lightseagreen", 0x20b2aa),
    ("lightskyblue", 0x87cefa),
    ("lightslategray", 0x778899),
    ("lightslategrey", 0x778899),
    ("lightsteelblue", 0xb0c4de),
    ("lightyellow", 0xffffe0),
    ("lime", 0x00ff00),
    ("limegreen", 0x32cd32),
    ("linen", 0xfaf0e6),
    ("magenta", 0xff00ff),
    ("maroon", 0x800000),
    ("mediumaquamarine", 0x66cdaa),
    ("mediumblue", 0x0000cd),
    ("mediumorchid", 0xba55d3),
    ("mediumpurple", 0x9370db),
    ("mediumseagreen", 0x3cb371),
    ("mediumslateblue", 0x7b68ee),
    ("mediumspringgreen", 0x00fa9a),
    ("mediumturquoise", 0x48d1cc),
    ("mediumvioletred", 0xc71585),
    ("midnightblue", 0x191970),
    ("mintcream", 0xf5fffa),
    ("mistyrose", 0xffe4e1),
    ("moccasin", 0xffe4b5),
    ("navajowhite", 0xffdead),
    ("navy", 0x000080),
    ("oldlace", 0xfdf5e6),
    ("olive", 0x808000),
    ("olivedrab", 0x6b8e23),
    ("orange", 0xffa500),
    ("orangered", 0xff4500),
    ("orchid", 0xda70d6),
    ("palegoldenrod", 0xeee8aa),
    ("palegreen", 0x98fb98),
    ("paleturquoise", 0xafeeee),
    ("palevioletred", 0xdb7093),
    ("papayawhip", 0xffefd5),
    ("peachpuff", 0xffdab9),
    ("peru", 0xcd853f),
    ("pink", 0xffc0cb),
    ("plum", 0xdda0dd),
    ("powderblue", 0xb0e0e6),
    ("purple", 0x800080),
    ("red", 0xff0000),
    ("rosybrown", 0xbc8f8f),
    ("royalblue", 0x4169e1),
    ("saddlebrown", 0x8b4513),
    ("salmon", 0xfa8072),
    ("sandybrown", 0xf4a460),
    ("seagreen", 0x2e8b57),
    ("seashell", 0xfff5ee),
    ("sienna", 0xa0522d),
    ("silver", 0xc0c0c0),
    ("skyblue", 0x87ceeb),
    ("slateblue", 0x6a5acd),
    ("slategray", 0x708090),
    ("slategrey", 0x708090),
    ("snow", 0xfffafa),
    ("springgreen", 0x00ff7f),
    ("steelblue", 0x4682b4),
    ("tan", 0xd2b48c),
    ("teal", 0x008080),
    ("thistle", 0xd8bfd8),
    ("tomato", 0xff6347),
    ("turquoise", 0x40e0d0),
    ("violet", 0xee82ee),
    ("wheat", 0xf5deb3),
    ("white", 0xffffff),
    ("whitesmoke", 0xf5f5f5),
    ("yellow", 0xffff00),
    ("yellowgreen", 0x9acd32),
];

fn parse_named_color(source: &str) -> Option<Color> {
    let index = CSS_COLOR_3_NAMED_COLORS
        .binary_search_by(|(name, _)| {
            name.bytes()
                .map(|byte| byte.to_ascii_lowercase())
                .cmp(source.bytes().map(|byte| byte.to_ascii_lowercase()))
        })
        .ok()?;
    let rgb = CSS_COLOR_3_NAMED_COLORS[index].1;
    Some(Color::rgb((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8))
}

fn color_function_arguments<'a>(source: &'a str, name: &str) -> Option<&'a str> {
    let open = source.find('(')?;
    if !source[..open].eq_ignore_ascii_case(name) {
        return None;
    }
    source[open + 1..].strip_suffix(')')
}

fn parse_rgb_color(arguments: &str) -> Option<Color> {
    let mut components = arguments.split(',');
    let (red, green, blue) = parse_rgb_channels(&mut components)?;
    if components.next().is_some() {
        return None;
    }
    Some(Color::rgb(red, green, blue))
}

fn parse_rgba_color(arguments: &str) -> Option<Color> {
    let mut components = arguments.split(',');
    let (red, green, blue) = parse_rgb_channels(&mut components)?;
    let alpha = parse_rgba_alpha(components.next()?)?;
    if components.next().is_some() {
        return None;
    }
    Some(Color::rgba(red, green, blue, alpha))
}

fn parse_hsl_color(arguments: &str) -> Option<Color> {
    let mut components = arguments.split(',');
    let (red, green, blue) = parse_hsl_channels(&mut components)?;
    if components.next().is_some() {
        return None;
    }
    Some(Color::rgb(red, green, blue))
}

fn parse_hsla_color(arguments: &str) -> Option<Color> {
    let mut components = arguments.split(',');
    let (red, green, blue) = parse_hsl_channels(&mut components)?;
    let alpha = parse_rgba_alpha(components.next()?)?;
    if components.next().is_some() {
        return None;
    }
    Some(Color::rgba(red, green, blue, alpha))
}

fn parse_hsl_channels<'a>(components: &mut impl Iterator<Item = &'a str>) -> Option<(u8, u8, u8)> {
    let hue = parse_css_hue_degrees(trim_css_whitespace(components.next()?))?;
    let saturation = parse_css_percentage(components.next()?)?;
    let lightness = parse_css_percentage(components.next()?)?;
    Some(hsl_to_rgb(hue, saturation, lightness))
}

fn parse_css_percentage(source: &str) -> Option<f64> {
    let percentage = trim_css_whitespace(source).strip_suffix('%')?;
    let value = parse_css_number(percentage)?;
    (!value.is_nan()).then_some(value.clamp(0.0, 100.0))
}

fn parse_css_hue_degrees(source: &str) -> Option<f64> {
    let hue = parse_css_number(source)?;
    if hue.is_finite() {
        return Some(hue.rem_euclid(360.0));
    }
    decimal_hue_degrees(source)
}

fn decimal_hue_degrees(source: &str) -> Option<f64> {
    let (negative, source) = match source.as_bytes().first()? {
        b'-' => (true, &source[1..]),
        b'+' => (false, &source[1..]),
        _ => (false, source),
    };
    let (mantissa, exponent) = source.find(['e', 'E']).map_or((source, 0), |index| {
        let exponent = source[index + 1..].parse::<i128>().unwrap_or_else(|_| {
            if source.as_bytes().get(index + 1) == Some(&b'-') {
                i128::MIN
            } else {
                i128::MAX
            }
        });
        (&source[..index], exponent)
    });
    let integer_digits = mantissa
        .bytes()
        .take_while(|byte| *byte != b'.')
        .filter(u8::is_ascii_digit)
        .count();
    let digit_count = mantissa.bytes().filter(u8::is_ascii_digit).count();
    let decimal_position = exponent.saturating_add(integer_digits as i128);
    let integer_count = usize::try_from(decimal_position.max(0))
        .unwrap_or(usize::MAX)
        .min(digit_count);
    let mut digits = mantissa.bytes().filter(u8::is_ascii_digit);
    let mut remainder = 0_u16;
    for digit in digits.by_ref().take(integer_count) {
        remainder = (remainder * 10 + u16::from(digit - b'0')) % 360;
    }

    let fraction = if decimal_position >= digit_count as i128 {
        remainder = (u32::from(remainder)
            * u32::from(ten_power_mod_360(
                (decimal_position - digit_count as i128) as u128,
            ))
            % 360) as u16;
        0.0
    } else if decimal_position > 0 {
        decimal_fraction(digits)
    } else {
        decimal_fraction_with_leading_zeros(
            mantissa.bytes().filter(u8::is_ascii_digit),
            decimal_position.saturating_neg() as u128,
        )
    };
    let hue = f64::from(remainder) + fraction;
    Some(if negative { -hue } else { hue }.rem_euclid(360.0))
}

fn decimal_fraction(digits: impl Iterator<Item = u8>) -> f64 {
    decimal_fraction_with_leading_zeros(digits, 0)
}

fn decimal_fraction_with_leading_zeros(
    mut digits: impl Iterator<Item = u8>,
    leading_zeros: u128,
) -> f64 {
    if leading_zeros >= 17 {
        return 0.0;
    }
    let mut place = 0.1_f64.powi(leading_zeros as i32);
    let mut fraction = 0.0;
    for digit in digits.by_ref().take(17 - leading_zeros as usize) {
        fraction += f64::from(digit - b'0') * place;
        place *= 0.1;
    }
    fraction
}

fn ten_power_mod_360(mut exponent: u128) -> u16 {
    let mut power = 1_u32;
    let mut base = 10_u32;
    while exponent != 0 {
        if exponent & 1 != 0 {
            power = power * base % 360;
        }
        base = base * base % 360;
        exponent >>= 1;
    }
    power as u16
}

fn hsl_to_rgb(hue: f64, saturation: f64, lightness: f64) -> (u8, u8, u8) {
    let saturation = saturation / 100.0;
    let lightness = lightness / 100.0;
    let a = saturation * lightness.min(1.0 - lightness);
    let channel = |n: f64| {
        let k = (n + hue / 30.0).rem_euclid(12.0);
        (lightness - a * (-1.0_f64).max((k - 3.0).min(9.0 - k).min(1.0))).clamp(0.0, 1.0)
    };
    let to_byte = |value: f64| (value * 255.0).round() as u8;
    (
        to_byte(channel(0.0)),
        to_byte(channel(8.0)),
        to_byte(channel(4.0)),
    )
}

fn parse_rgb_channels<'a>(components: &mut impl Iterator<Item = &'a str>) -> Option<(u8, u8, u8)> {
    let (red, percentage) = parse_rgb_component(components.next()?)?;
    let (green, green_percentage) = parse_rgb_component(components.next()?)?;
    let (blue, blue_percentage) = parse_rgb_component(components.next()?)?;
    if percentage != green_percentage || percentage != blue_percentage {
        return None;
    }
    Some((red, green, blue))
}

fn parse_rgba_alpha(source: &str) -> Option<u8> {
    let alpha = parse_css_number(trim_css_whitespace(source))?;
    if alpha.is_nan() {
        return None;
    }
    Some((alpha.clamp(0.0, 1.0) * 255.0).round() as u8)
}

fn parse_rgb_component(source: &str) -> Option<(u8, bool)> {
    let source = trim_css_whitespace(source);
    if let Some(percentage) = source.strip_suffix('%') {
        let percentage = parse_css_number(percentage)?;
        if percentage.is_nan() {
            return None;
        }
        return Some((
            (percentage.clamp(0.0, 100.0) * 255.0 / 100.0).round() as u8,
            true,
        ));
    }

    let bytes = source.as_bytes();
    let (negative, digits) = match bytes.first()? {
        b'-' => (true, &bytes[1..]),
        b'+' => (false, &bytes[1..]),
        _ => (false, bytes),
    };
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    if negative {
        return Some((0, false));
    }

    let value = digits.iter().fold(0_u16, |value, digit| {
        (value * 10 + u16::from(*digit - b'0')).min(255)
    });
    Some((value as u8, false))
}

fn trim_css_whitespace(source: &str) -> &str {
    source.trim_matches(is_css_whitespace)
}

fn is_css_whitespace(character: char) -> bool {
    matches!(character, ' ' | '\t' | '\n' | '\r' | '\x0c')
}

fn parse_css_number(source: &str) -> Option<f64> {
    let bytes = source.as_bytes();
    let mut index = usize::from(matches!(bytes.first(), Some(b'+' | b'-')));
    let integer_start = index;
    while bytes.get(index).is_some_and(u8::is_ascii_digit) {
        index += 1;
    }
    let has_integer = index > integer_start;

    let mut has_fraction = false;
    if bytes.get(index) == Some(&b'.') {
        index += 1;
        let fraction_start = index;
        while bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
        }
        has_fraction = index > fraction_start;
        if !has_fraction {
            return None;
        }
    }
    if !has_integer && !has_fraction {
        return None;
    }

    if matches!(bytes.get(index), Some(b'e' | b'E')) {
        index += 1;
        if matches!(bytes.get(index), Some(b'+' | b'-')) {
            index += 1;
        }
        let exponent_start = index;
        while bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
        }
        if index == exponent_start {
            return None;
        }
    }
    if index != bytes.len() {
        return None;
    }

    source.parse().ok()
}

fn hex_pair(bytes: &[u8]) -> Option<u8> {
    Some(hex_digit(*bytes.first()?)? * 16 + hex_digit(*bytes.get(1)?)?)
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        AbsoluteFontSizeKeyword, CSS_COLOR_3_NAMED_COLORS, Combinator, Declaration, FontSizeValue,
        FontWeightValue, GapValue, LetterSpacingValue, LineHeightCalculation, LineHeightValue,
        NthChild, OutlineLengthValue, OutlineShorthandValue, Property, RadiusComponent,
        RadiusPairValue, RelativeFontSizeKeyword, RelativeLengthCalculation, RuleIndex,
        SelectorMatchScratch, SpacingLength, TabSizeValue, TextIndentLength, TextIndentValue,
        WordSpacingValue, parse_color, parse_declarations, parse_declarations_with_importance,
        parse_length, parse_selector, parse_sizing_length, parse_stylesheet,
        parse_stylesheet_for_viewport,
    };
    use crate::{
        AlignContent, AlignItems, AlignSelf, BackgroundClip, BorderStyle, BoxSizing, CaretColor,
        Color, Cursor, FlexBasis, FlexDirection, FlexWrap, Hyphens, JustifyContent,
        LengthPercentage, LineBreak, MediaViewport, ObjectFit, ObjectPosition, OutlineStyle,
        Overflow, OverflowWrap, OverscrollBehavior, OverscrollBehaviorValue, PointerEvents,
        Position, ScrollbarColorValue, ScrollbarWidth, ScrollbarWidthValue, TextAlign,
        TextAlignLast, TextDecorationLine, TextDecorationStyle, TextJustify, TextTransform,
        TextTransformCase, TextTransformComponents, UserSelect, VerticalAlign, Visibility,
        WhiteSpace, WordBreak,
    };
    use acro_dom::{Attribute, Document, NodeKind};

    #[test]
    fn parses_css_color_3_rgb_integer_and_percentage_functions() {
        assert_eq!(
            parse_color("RGB( 12, 34, 56 )"),
            Some(Color::rgb(12, 34, 56))
        );
        assert_eq!(
            parse_color("rgb(100%, 50%, 0%)"),
            Some(Color::rgb(255, 128, 0))
        );
        assert_eq!(
            parse_color("rgb(-1, +256, 300)"),
            Some(Color::rgb(0, 255, 255))
        );
        assert_eq!(
            parse_color("rgb(-10%, 50.0%, 110%)"),
            Some(Color::rgb(0, 128, 255))
        );
        assert_eq!(
            parse_color("rgb(100000000000000000000000000000000000000%, 0%, 0%)"),
            Some(Color::rgb(255, 0, 0))
        );
        assert_eq!(
            parse_color("rgb(-100000000000000000000000000000000000000%, 0%, 0%)"),
            Some(Color::rgb(0, 0, 0))
        );
        assert_eq!(
            parse_declarations("color: rgb(1e10000%, -1e10000%, 0%);"),
            [Property::Color(Color::rgb(255, 0, 0))]
        );
    }

    #[test]
    fn parses_terminal_important_annotations() {
        assert_eq!(
            parse_declarations_with_importance(
                "color: red ! IMPORTANT; background-color: blue!important; visibility: hidden ! important; color: navy !importantized; width: 8px !important later;",
            ),
            [
                Declaration {
                    property: Property::Color(Color::rgb(255, 0, 0)),
                    important: true,
                },
                Declaration {
                    property: Property::BackgroundColor(Some(Color::rgb(0, 0, 255))),
                    important: true,
                },
                Declaration {
                    property: Property::Visibility(Visibility::Hidden),
                    important: true,
                },
            ]
        );
    }

    #[test]
    fn parses_background_clip_keywords_and_ignores_unsupported_values() {
        assert_eq!(
            parse_declarations(
                "background-clip:BORDER-BOX;background-clip:padding-box;background-clip:Content-Box;background-clip:INITIAL;background-clip:UnSeT;background-clip:InHeRiT;background-clip:text;background-clip:border-box padding-box;background-clip:initially;background-clip:unset padding-box;background-clip:inherit padding-box;background-clip:revert;"
            ),
            [
                Property::BackgroundClip(BackgroundClip::BorderBox),
                Property::BackgroundClip(BackgroundClip::PaddingBox),
                Property::BackgroundClip(BackgroundClip::ContentBox),
                Property::BackgroundClip(BackgroundClip::BorderBox),
                Property::BackgroundClip(BackgroundClip::BorderBox),
                Property::BackgroundClipInherit,
            ]
        );
    }

    #[test]
    fn parses_finite_opacity_numbers_and_clamps_to_unit_interval() {
        assert_eq!(
            parse_declarations(
                "opacity:0; opacity:.25; opacity:1e-3; opacity:-2; opacity:3; opacity:+0.5;"
            ),
            [
                Property::Opacity(0.0),
                Property::Opacity(0.25),
                Property::Opacity(0.001),
                Property::Opacity(0.0),
                Property::Opacity(1.0),
                Property::Opacity(0.5),
            ]
        );
        assert!(parse_declarations(
            "opacity:; opacity:NaN; opacity:Infinity; opacity:1e309; opacity:1e; opacity:0.5px; opacity:calc(0.5); opacity:var(--alpha);"
        )
        .is_empty());
    }

    #[test]
    fn parses_css_color_4_hex_alpha_notation() {
        for (source, expected) in [
            ("#1234", Color::rgba(0x11, 0x22, 0x33, 0x44)),
            ("#aBcD", Color::rgba(0xaa, 0xbb, 0xcc, 0xdd)),
            ("#1230", Color::rgba(0x11, 0x22, 0x33, 0)),
            ("#123f", Color::rgba(0x11, 0x22, 0x33, 255)),
            ("#12345678", Color::rgba(0x12, 0x34, 0x56, 0x78)),
            ("#AbCdEf00", Color::rgba(0xab, 0xcd, 0xef, 0)),
            ("#123456ff", Color::rgba(0x12, 0x34, 0x56, 255)),
        ] {
            assert_eq!(parse_color(source), Some(expected), "{source}");
        }

        assert_eq!(
            parse_declarations("color: #1234; background-color: #12345678; border-color: #aBcD;"),
            [
                Property::Color(Color::rgba(0x11, 0x22, 0x33, 0x44)),
                Property::BackgroundColor(Some(Color::rgba(0x12, 0x34, 0x56, 0x78))),
                Property::BorderColor([Some(Color::rgba(0xaa, 0xbb, 0xcc, 0xdd)); 4]),
            ]
        );
    }

    #[test]
    fn parses_solid_color_background_shorthand_atomically() {
        assert_eq!(
            parse_declarations("background: #123456; background: rgb(1, 2, 3);"),
            [
                Property::BackgroundShorthand(Some(Color::rgb(0x12, 0x34, 0x56))),
                Property::BackgroundShorthand(Some(Color::rgb(1, 2, 3))),
            ]
        );
        assert_eq!(
            parse_declarations("background: none; background: initial; background: unset;"),
            [Property::BackgroundShorthand(Some(Color::TRANSPARENT)); 3]
        );
        assert!(parse_declarations("background: red no-repeat; background: red, blue;").is_empty());
    }

    #[test]
    fn parses_current_color_for_background_color_and_shorthand() {
        assert_eq!(
            parse_declarations("background-color: CURRENTCOLOR; background: currentColor;"),
            [
                Property::BackgroundColor(None),
                Property::BackgroundShorthand(None),
            ]
        );
    }

    #[test]
    fn parses_background_color_inherit_without_changing_shorthand_values() {
        assert_eq!(
            parse_declarations(
                "background-color: INHERIT; background-color: inherited; background: inherit;"
            ),
            [
                Property::BackgroundColorInherit,
                Property::BackgroundShorthandInherit
            ]
        );
    }

    #[test]
    fn parses_background_color_initial_and_unset_as_transparent() {
        assert_eq!(
            parse_declarations(
                "background-color: INITIAL; background-color: UnSeT; background-color: initially; background-color: unset red; background-color: revert;"
            ),
            [Property::BackgroundColor(Some(Color::TRANSPARENT)); 2]
        );
    }

    #[test]
    fn parses_only_the_exact_background_inherit_keyword_case_insensitively() {
        assert_eq!(
            parse_declarations(
                "background: INHERIT; background: inherited; background: inherit red; background: inherit, red; background: revert;"
            ),
            [Property::BackgroundShorthandInherit]
        );
    }

    #[test]
    fn parses_current_color_on_color_as_inherit() {
        assert_eq!(
            parse_declarations("color: CURRENTCOLOR; color: red;"),
            [
                Property::ColorCurrentColor,
                Property::Color(Color::rgb(255, 0, 0)),
            ]
        );
    }

    #[test]
    fn parses_explicit_color_inherit_case_insensitively() {
        assert_eq!(
            parse_declarations("color: INHERIT; color: inherit; color: inherited;"),
            [Property::ColorInherit, Property::ColorInherit]
        );
    }

    #[test]
    fn rejects_malformed_css_color_4_hex_and_keeps_prior_valid_declaration() {
        for source in [
            "#12",
            "#12345",
            "#1234567",
            "#123456789",
            "#12xz",
            "#123g",
            "#1234567z",
        ] {
            assert_eq!(parse_color(source), None, "{source}");
        }

        assert_eq!(
            parse_declarations("color: #123456; color: #12345; color: #12xz;"),
            [Property::Color(Color::rgb(0x12, 0x34, 0x56))]
        );
    }

    #[test]
    fn parses_all_css_color_3_basic_color_keywords() {
        for (name, expected) in [
            ("aqua", Color::rgb(0, 255, 255)),
            ("black", Color::rgb(0, 0, 0)),
            ("blue", Color::rgb(0, 0, 255)),
            ("fuchsia", Color::rgb(255, 0, 255)),
            ("gray", Color::rgb(128, 128, 128)),
            ("green", Color::rgb(0, 128, 0)),
            ("lime", Color::rgb(0, 255, 0)),
            ("maroon", Color::rgb(128, 0, 0)),
            ("navy", Color::rgb(0, 0, 128)),
            ("olive", Color::rgb(128, 128, 0)),
            ("purple", Color::rgb(128, 0, 128)),
            ("red", Color::rgb(255, 0, 0)),
            ("silver", Color::rgb(192, 192, 192)),
            ("teal", Color::rgb(0, 128, 128)),
            ("white", Color::rgb(255, 255, 255)),
            ("yellow", Color::rgb(255, 255, 0)),
        ] {
            assert_eq!(parse_color(name), Some(expected), "{name}");
        }

        assert_eq!(parse_color("FUCHSIA"), Some(Color::rgb(255, 0, 255)));
        assert_eq!(parse_color("GREY"), Some(Color::rgb(128, 128, 128)));
        assert_eq!(parse_color("RebeccaPurple"), None);
        assert_eq!(
            parse_declarations("color: fuchsia; background-color: lime; border-color: teal;"),
            [
                Property::Color(Color::rgb(255, 0, 255)),
                Property::BackgroundColor(Some(Color::rgb(0, 255, 0))),
                Property::BorderColor([Some(Color::rgb(0, 128, 128)); 4]),
            ]
        );
    }

    #[test]
    fn parses_extended_css_color_3_keyword_values() {
        for (name, expected) in [
            ("AlIceBluE", Color::rgb(240, 248, 255)),
            ("chartreuse", Color::rgb(127, 255, 0)),
            ("darkslategrey", Color::rgb(47, 79, 79)),
            ("yellowgreen", Color::rgb(154, 205, 50)),
        ] {
            assert_eq!(parse_color(name), Some(expected), "{name}");
        }
        assert_eq!(parse_color("RebeccaPurple"), None);
    }

    #[test]
    fn css_color_3_named_color_table_is_sorted_and_complete() {
        assert_eq!(CSS_COLOR_3_NAMED_COLORS.len(), 147);
        assert!(
            CSS_COLOR_3_NAMED_COLORS
                .windows(2)
                .all(|pair| pair[0].0 < pair[1].0)
        );

        for (name, rgb) in CSS_COLOR_3_NAMED_COLORS {
            assert_eq!(
                parse_color(name),
                Some(Color::rgb(
                    (*rgb >> 16) as u8,
                    (*rgb >> 8) as u8,
                    *rgb as u8
                )),
                "{name}"
            );
        }
    }

    #[test]
    fn parses_css_color_3_rgba_with_clipped_numeric_alpha() {
        assert_eq!(
            parse_color("RGBA(100%, 50%, 0%, 0.5)"),
            Some(Color::rgba(255, 128, 0, 128))
        );
        assert_eq!(
            parse_color("rgba(255, 0, 0, 1)"),
            Some(Color::rgba(255, 0, 0, 255))
        );
        assert_eq!(
            parse_color("rgba(0, 0, 0, 0.25)"),
            Some(Color::rgba(0, 0, 0, 64))
        );
        assert_eq!(
            parse_color("rgba(0, 0, 0, -1)"),
            Some(Color::rgba(0, 0, 0, 0))
        );
        assert_eq!(
            parse_color("rgba(0, 0, 0, 2)"),
            Some(Color::rgba(0, 0, 0, 255))
        );
        assert_eq!(
            parse_color("rgba(0, 0, 0, 1e10000)"),
            Some(Color::rgba(0, 0, 0, 255))
        );
        assert_eq!(
            parse_declarations("color: rgba(255, 0, 0, 0.5);"),
            [Property::Color(Color::rgba(255, 0, 0, 128))]
        );
    }

    #[test]
    fn parses_css_color_3_hsl_with_wrapped_hue_and_clipped_percentages() {
        assert_eq!(
            parse_color("HSL(0, 100%, 50%)"),
            Some(Color::rgb(255, 0, 0))
        );
        assert_eq!(
            parse_color("hsl(120, 100%, 50%)"),
            Some(Color::rgb(0, 255, 0))
        );
        assert_eq!(
            parse_color("hsl(240, 100%, 50%)"),
            Some(Color::rgb(0, 0, 255))
        );
        assert_eq!(
            parse_color("hsl(-120, 100%, 50%)"),
            Some(Color::rgb(0, 0, 255))
        );
        assert_eq!(
            parse_color("hsl(480, 100%, 50%)"),
            Some(Color::rgb(0, 255, 0))
        );
        assert_eq!(
            parse_color("hsl(10, 150%, 50%)"),
            Some(Color::rgb(255, 43, 0))
        );
        assert_eq!(
            parse_color("hsl(120, -10%, 50%)"),
            Some(Color::rgb(128, 128, 128))
        );
        assert_eq!(
            parse_color("hsl(240, 100%, -10%)"),
            Some(Color::rgb(0, 0, 0))
        );
        assert_eq!(
            parse_color("hsl(1e10000, 100%, 50%)"),
            parse_color("hsl(280, 100%, 50%)")
        );
        assert_eq!(
            parse_color("hsl(-1e10000, 100%, 50%)"),
            parse_color("hsl(80, 100%, 50%)")
        );
        assert_eq!(
            parse_declarations("color: hsl(120, 100%, 25%);"),
            [Property::Color(Color::rgb(0, 128, 0))]
        );
    }

    #[test]
    fn parses_css_color_3_hsla_with_clipped_numeric_alpha() {
        assert_eq!(
            parse_color("HSLA(216, 72%, 56.5%, 0.35)"),
            Some(Color::rgba(64, 128, 224, 89))
        );
        assert_eq!(
            parse_color("hsla(0, 100%, 50%, 1)"),
            Some(Color::rgba(255, 0, 0, 255))
        );
        assert_eq!(
            parse_color("hsla(0, 100%, 50%, -1)"),
            Some(Color::rgba(255, 0, 0, 0))
        );
        assert_eq!(
            parse_color("hsla(0, 100%, 50%, 2)"),
            Some(Color::rgba(255, 0, 0, 255))
        );
        assert_eq!(
            parse_declarations("background-color: hsla(216, 72%, 56.5%, 0.35);"),
            [Property::BackgroundColor(Some(Color::rgba(
                64, 128, 224, 89
            )))]
        );
    }

    #[test]
    fn trims_css_whitespace_without_accepting_unicode_space() {
        assert_eq!(
            parse_color("hsl(\t120,\n100%,\x0c50%\r)"),
            Some(Color::rgb(0, 255, 0))
        );
        assert_eq!(
            parse_color("hsla(0, 100%, 50%,\r0.5\t)"),
            Some(Color::rgba(255, 0, 0, 128))
        );
        assert_eq!(
            parse_color("rgb(\t255,\n0,\x0c0\r)"),
            Some(Color::rgb(255, 0, 0))
        );

        for source in [
            "hsl(0,\u{00a0}100%, 50%)",
            "hsl(0, 100%,\u{00a0}50%)",
            "hsla(0, 100%, 50%,\u{00a0}0.5)",
            "rgb(\u{00a0}255, 0, 0)",
            "\u{00a0}hsl(0, 100%, 50%)",
            "hsl(0, 100%, 50%)\u{00a0}",
        ] {
            assert_eq!(parse_color(source), None, "{source}");
        }

        assert_eq!(
            parse_declarations(
                "color: \u{00a0}hsl(0, 100%, 50%)\u{00a0}; color: hsl(120, 100%, 50%);"
            ),
            [Property::Color(Color::rgb(0, 255, 0))]
        );
        assert_eq!(
            parse_declarations(
                "\u{00a0}color: red; width: \u{00a0}10px\u{00a0}; line-height: \u{00a0}1.5\u{00a0}; color: blue; width: 20px; line-height: 2;"
            ),
            [
                Property::Color(Color::rgb(0, 0, 255)),
                Property::Width(Some(LengthPercentage::Length(20.0))),
                Property::LineHeight(LineHeightValue::Number(2.0)),
            ]
        );
    }

    #[test]
    fn ignores_malformed_or_unsupported_hsl_color_functions_atomically() {
        for source in [
            "hsl()",
            "hsl(0, 50%)",
            "hsl(0, 50%, 50%, 1)",
            "hsl(0deg, 100%, 50%)",
            "hsl(0, 50, 50%)",
            "hsl(0, 50%, 50)",
            "hsl(1.%, 50%, 50%)",
            "hsl(NaN, 50%, 50%)",
            "hsl(0 100% 50%)",
            "hsl(0, 100%, 50%) trailing",
            "hsla()",
            "hsla(0, 50%, 50%)",
            "hsla(0, 50%, 50%, 0.5, 1)",
            "hsla(0, 50%, 50%, 50%)",
            "hsla(0, 50%, 50%, 1.)",
        ] {
            assert_eq!(parse_color(source), None, "{source}");
        }

        assert_eq!(
            parse_declarations("color: hsl(0deg, 100%, 50%); color: blue;"),
            [Property::Color(Color::rgb(0, 0, 255))]
        );
    }

    #[test]
    fn ignores_malformed_or_unsupported_rgb_color_functions_atomically() {
        for source in [
            "rgb()",
            "rgb(1, 2)",
            "rgb(1, 2, 3, 4)",
            "rgb(1, 2%, 3)",
            "rgb(1.5, 2, 3)",
            "rgb(NaN%, 2%, 3%)",
            "rgb(inf%, 2%, 3%)",
            "rgb(1e+%, 2%, 3%)",
            "rgb(1.%, 2%, 3%)",
            "rgb(1.e2%, 2%, 3%)",
            "rgb(1 2 3)",
            "rgb(1, 2, 3) trailing",
            "rgb(1, 2, 3, 0.5)",
            "rgba()",
            "rgba(1, 2, 3)",
            "rgba(1, 2, 3, 0.5, 1)",
            "rgba(1, 2%, 3, 0.5)",
            "rgba(1, 2, 3, 50%)",
            "rgba(1, 2, 3, NaN)",
            "rgba(1, 2, 3, 1.)",
        ] {
            assert_eq!(parse_color(source), None, "{source}");
        }

        assert_eq!(
            parse_declarations("color: rgb(1, 2%, 3); background-color: rgb(1, 2, 3);"),
            [Property::BackgroundColor(Some(Color::rgb(1, 2, 3)))]
        );
        assert_eq!(
            parse_declarations("color: blue; color: rgba(1, 2, 3, 50%);"),
            [Property::Color(Color::rgb(0, 0, 255))]
        );
    }

    #[test]
    fn parses_zero_without_a_unit_and_nonzero_ascii_case_insensitive_pixels() {
        assert_eq!(parse_length("0", false), Some(0.0));
        assert_eq!(parse_length("+0", false), Some(0.0));
        assert_eq!(parse_length("-0", false), Some(-0.0));
        assert_eq!(parse_length("12px", false), Some(12.0));
        assert_eq!(parse_length("12pX", false), Some(12.0));
        assert_eq!(parse_length("12", false), None);
        assert_eq!(parse_length("12 px", false), None);
        assert_eq!(parse_length("-1px", false), None);
        assert_eq!(parse_length("-1PX", true), Some(-1.0));
        assert_eq!(parse_length("NaNpx", true), None);
    }

    #[test]
    fn absolute_length_units_convert_to_css_pixels() {
        for (source, expected) in [
            ("96px", 96.0),
            ("1in", 96.0),
            ("2.54cm", 96.0),
            ("25.4mm", 96.0),
            ("101.6Q", 96.0),
            ("72pt", 96.0),
            ("6pc", 96.0),
        ] {
            let value = parse_length(source, false).expect("absolute length is supported");
            assert!((value - expected).abs() < 0.0001, "{source}: {value}");
        }

        assert_eq!(parse_length("+0", false), Some(0.0));
        assert_eq!(parse_length("3.4028235e38px", false), Some(f32::MAX));
        assert_eq!(parse_length("-1pt", false), None);
        assert_eq!(parse_length("-1e-50in", false), None);
        assert_eq!(parse_length("-1e-324px", false), None);
        assert!((parse_length("-1PT", true).unwrap() + (96.0 / 72.0)).abs() < 0.0001);
        for source in [
            "1 px",
            "1em",
            "1rem",
            "3.5e38px",
            "1e100in",
            "NaNpt",
            "Infinitycm",
        ] {
            assert_eq!(parse_length(source, true), None, "{source}");
        }
    }

    #[test]
    fn absolute_length_calc_sums_follow_css_whitespace_and_term_limits() {
        assert_eq!(parse_length("calc(1px)", false), Some(1.0));
        assert_eq!(parse_length("calc(12px + 1in)", false), Some(108.0));
        assert_eq!(parse_length("CALC(1in - 12pt + 1pc)", false), Some(96.0));
        assert_eq!(parse_length("calc(1px - 4px)", false), None);
        assert_eq!(parse_length("calc(1px - 4px)", true), Some(-3.0));
        assert_eq!(parse_length("calc(-1e-50in)", false), None);
        assert_eq!(parse_length("calc(-1e-324px)", false), None);

        let mut twenty_terms = String::from("calc(");
        for term in 0..20 {
            if term != 0 {
                twenty_terms.push_str(" + ");
            }
            twenty_terms.push_str("1px");
        }
        twenty_terms.push(')');
        assert_eq!(parse_length(&twenty_terms, false), Some(20.0));
        twenty_terms.insert_str(twenty_terms.len() - 1, " + 1px");
        assert_eq!(parse_length(&twenty_terms, false), None);

        for source in [
            "calc()",
            "calc(1px +)",
            "calc(1px 2px)",
            "calc(1px+ 2px)",
            "calc(1px +2px)",
            "calc(1px + 2em)",
            "calc(1px + 2vw)",
            "calc(1px + 2%)",
            "calc(0 + 1px)",
            "calc(1px * 2)",
            "calc(1px / 2)",
            "calc((1px + 2px))",
            "calc(1e308in + 1px)",
            "calc(1e-324px + 1px)",
            "calc(3.5e38px + 1px)",
        ] {
            assert_eq!(parse_length(source, true), None, "{source}");
        }
    }

    #[test]
    fn viewport_calc_terms_use_viewport_axes_and_keep_the_term_limit() {
        let viewport = Some(MediaViewport::new(800.0, 600.0));
        assert_eq!(
            parse_sizing_length("calc(10VW + 24px)", false, viewport),
            Some(104.0)
        );
        assert_eq!(
            parse_sizing_length("calc(20vh - 10px)", false, viewport),
            Some(110.0)
        );
        assert_eq!(
            parse_sizing_length("calc(1vmin + 2px)", false, viewport),
            Some(8.0)
        );
        assert_eq!(
            parse_sizing_length("calc(5vmax)", false, viewport),
            Some(40.0)
        );
        assert_eq!(
            parse_sizing_length("calc(1vw + 1vh + 1vmin + 1vmax)", false, viewport),
            Some(28.0)
        );
        assert_eq!(
            parse_sizing_length("calc(12px + 1in)", false, None),
            Some(108.0)
        );
        assert_eq!(parse_sizing_length("calc(10vw + 1px)", false, None), None);
        assert_eq!(
            parse_sizing_length(
                "calc(1vw + 1px)",
                false,
                Some(MediaViewport::new(f32::NAN, 600.0))
            ),
            None
        );
        assert_eq!(
            parse_sizing_length(
                "calc(1vh + 1px)",
                false,
                Some(MediaViewport::new(f32::NAN, 600.0))
            ),
            Some(7.0)
        );
        assert_eq!(
            parse_sizing_length(
                "calc(1vmin + 1px)",
                false,
                Some(MediaViewport::new(800.0, f32::INFINITY))
            ),
            None
        );
        assert_eq!(
            parse_sizing_length("calc(1px - 2px)", false, viewport),
            None
        );
        assert_eq!(
            parse_sizing_length("calc(1px - 2px)", true, viewport),
            Some(-1.0)
        );
        assert_eq!(parse_sizing_length("calc(1e308vw)", false, viewport), None);

        let mut twenty_terms = String::from("calc(");
        for term in 0..20 {
            if term != 0 {
                twenty_terms.push_str(" + ");
            }
            twenty_terms.push_str("1vw");
        }
        twenty_terms.push(')');
        assert_eq!(
            parse_sizing_length(&twenty_terms, false, viewport),
            Some(160.0)
        );
        twenty_terms.insert_str(twenty_terms.len() - 1, " + 1vw");
        assert_eq!(parse_sizing_length(&twenty_terms, false, viewport), None);

        for source in [
            "calc(1vw+ 2px)",
            "calc(1vw +2px)",
            "calc(1vw + 2%)",
            "calc(1vw + 2rem)",
            "calc(1vw * 2)",
            "calc((1vw + 2px))",
        ] {
            assert_eq!(
                parse_sizing_length(source, false, viewport),
                None,
                "{source}"
            );
        }
    }

    #[test]
    fn parses_font_size_pixels_percentages_and_font_relative_units() {
        assert_eq!(
            parse_declarations(
                "font-size: 12px; font-size: 12pt; font-size: 125%; font-size: 1.5EM; font-size: 2.5ReM; font-size: 0"
            ),
            [
                Property::FontSize(FontSizeValue::Length(12.0)),
                Property::FontSize(FontSizeValue::Length(16.0)),
                Property::FontSize(FontSizeValue::Percentage(125.0)),
                Property::FontSize(FontSizeValue::Em(1.5)),
                Property::FontSize(FontSizeValue::Rem(2.5)),
                Property::FontSize(FontSizeValue::Length(0.0)),
            ]
        );
        assert!(parse_declarations("font-size: -1px; font-size: -1%; font-size: -1em; font-size: -1rem; font-size: NaN%; font-size: 1e100em; font-size: 1e100rem").is_empty());
    }

    #[test]
    fn parses_relative_font_weight_keywords_case_insensitively() {
        assert_eq!(
            parse_declarations(
                "font-weight: BOLDER; font-weight: LiGhTeR; font-weight: normal; font-weight: bold; font-weight: 600"
            ),
            [
                Property::FontWeight(FontWeightValue::Bolder),
                Property::FontWeight(FontWeightValue::Lighter),
                Property::FontWeight(FontWeightValue::Number(400)),
                Property::FontWeight(FontWeightValue::Number(700)),
                Property::FontWeight(FontWeightValue::Number(600)),
            ]
        );
        assert!(
            parse_declarations(
                "font-weight: 0; font-weight: 950; font-weight: 101; font-weight: 700.0"
            )
            .is_empty()
        );
    }

    #[test]
    fn parses_font_weight_css_wide_values_as_exact_case_insensitive_keywords() {
        assert_eq!(
            parse_declarations("font-weight: INITIAL; FONT-WEIGHT: InHeRiT; font-weight: UNSET"),
            [
                Property::FontWeight(FontWeightValue::Number(400)),
                Property::FontWeightInherit,
                Property::FontWeightInherit,
            ]
        );
        assert!(parse_declarations(
            "font-weight: initial bold; font-weight: unset 600; font-weight: inherit bold; font-weight: revert; font-weight: revert-layer"
        )
        .is_empty());
    }

    #[test]
    fn parses_font_style_css_wide_values_as_exact_case_insensitive_keywords() {
        assert_eq!(
            parse_declarations(
                "font-style: INITIAL; font-style: UNSET; font-style: InHeRiT; font-style: normal; font-style: italic; font-style: oblique"
            ),
            [
                Property::Italic(false),
                Property::ItalicInherit,
                Property::ItalicInherit,
                Property::Italic(false),
                Property::Italic(true),
                Property::Italic(true),
            ]
        );
        assert!(parse_declarations(
            "font-style: initial italic; font-style: inherit bold; font-style: unset normal; font-style: revert; font-style: revert-layer"
        )
        .is_empty());
    }

    #[test]
    fn parses_absolute_font_size_keywords_case_insensitively() {
        assert_eq!(
            parse_declarations(
                "font-size: xx-small; font-size: X-SMALL; font-size: Small; font-size: MEDIUM; font-size: Large; font-size: x-large; font-size: XX-LARGE"
            ),
            [
                Property::FontSize(FontSizeValue::AbsoluteKeyword(
                    AbsoluteFontSizeKeyword::XxSmall
                )),
                Property::FontSize(FontSizeValue::AbsoluteKeyword(
                    AbsoluteFontSizeKeyword::XSmall
                )),
                Property::FontSize(FontSizeValue::AbsoluteKeyword(
                    AbsoluteFontSizeKeyword::Small
                )),
                Property::FontSize(FontSizeValue::AbsoluteKeyword(
                    AbsoluteFontSizeKeyword::Medium
                )),
                Property::FontSize(FontSizeValue::AbsoluteKeyword(
                    AbsoluteFontSizeKeyword::Large
                )),
                Property::FontSize(FontSizeValue::AbsoluteKeyword(
                    AbsoluteFontSizeKeyword::XLarge
                )),
                Property::FontSize(FontSizeValue::AbsoluteKeyword(
                    AbsoluteFontSizeKeyword::XxLarge
                )),
            ]
        );
        assert!(parse_declarations("font-size: xxx-large").is_empty());
        assert_eq!(
            parse_declarations("font-size: LARGER; font-size: Smaller"),
            [
                Property::FontSize(FontSizeValue::RelativeKeyword(
                    RelativeFontSizeKeyword::Larger
                )),
                Property::FontSize(FontSizeValue::RelativeKeyword(
                    RelativeFontSizeKeyword::Smaller
                )),
            ]
        );
    }

    #[test]
    fn parses_font_size_css_wide_values_as_exact_case_insensitive_keywords() {
        assert_eq!(
            parse_declarations("font-size: INITIAL; font-size: InHeRiT; font-size: UNSET"),
            [
                Property::FontSize(FontSizeValue::AbsoluteKeyword(
                    AbsoluteFontSizeKeyword::Medium
                )),
                Property::FontSizeInherit,
                Property::FontSizeInherit,
            ]
        );
        assert!(parse_declarations(
            "font-size: initial 18px; font-size: inherit larger; font-size: unset 20px; font-size: revert; font-size: revert-layer"
        )
        .is_empty());
    }

    #[test]
    fn parses_solid_border_style_explicit_widths_and_uniform_color() {
        assert_eq!(
            parse_declarations(
                "border-width: 1px 2px 3px 4px; border-style: solid; border-color: currentColor; border-width: 1px -2px; border-color: red blue; border-style: dashed;"
            ),
            [
                Property::BorderWidths([1.0, 2.0, 3.0, 4.0]),
                Property::BorderStyles([BorderStyle::Solid; 4]),
                Property::BorderColor([None; 4]),
                Property::BorderColor([
                    Some(Color::rgb(255, 0, 0)),
                    Some(Color::rgb(0, 0, 255)),
                    Some(Color::rgb(255, 0, 0)),
                    Some(Color::rgb(0, 0, 255)),
                ]),
            ]
        );
    }

    #[test]
    fn expands_border_colors_and_parses_each_side_longhand() {
        let red = Some(Color::rgb(255, 0, 0));
        let blue = Some(Color::rgb(0, 0, 255));
        let green = Some(Color::rgb(0, 128, 0));
        let rgb = Some(Color::rgb(1, 2, 3));
        assert_eq!(
            parse_declarations(
                "border-color: red; border-color: red blue; border-color: red blue green; border-color: rgb(1, 2, 3) blue green currentColor; border-top-color: CURRENTCOLOR; border-right-color: #1234; border-bottom-color: teal; border-left-color: transparent;"
            ),
            [
                Property::BorderColor([red; 4]),
                Property::BorderColor([red, blue, red, blue]),
                Property::BorderColor([red, blue, green, blue]),
                Property::BorderColor([rgb, blue, green, None]),
                Property::BorderTopColor(None),
                Property::BorderRightColor(Some(Color::rgba(0x11, 0x22, 0x33, 0x44))),
                Property::BorderBottomColor(Some(Color::rgb(0, 128, 128))),
                Property::BorderLeftColor(Some(Color::TRANSPARENT)),
            ]
        );
    }

    #[test]
    fn parses_initial_and_unset_for_border_color_properties_only() {
        assert_eq!(
            parse_declarations(
                "border-color:INITIAL; border-color:UnSeT; border-top-color:INITIAL; border-right-color:UnSeT; border-bottom-color:initial; border-left-color:unset;"
            ),
            [
                Property::BorderColor([None; 4]),
                Property::BorderColor([None; 4]),
                Property::BorderTopColor(None),
                Property::BorderRightColor(None),
                Property::BorderBottomColor(None),
                Property::BorderLeftColor(None),
            ]
        );
        assert!(parse_declarations(
            "border-color:initial red; border-color:revert; border-top-color:unset red; border-right-color:initially; border-bottom-color:revert-layer; border-width:inherit 1px;"
        )
        .is_empty());
    }

    #[test]
    fn parses_initial_and_unset_for_border_style_properties_only() {
        assert_eq!(
            parse_declarations(
                "border-style:INITIAL; border-style:UnSeT; border-top-style:INITIAL; border-right-style:unset; border-bottom-style:initial; border-left-style:UNSET;"
            ),
            [
                Property::BorderStyles([BorderStyle::None; 4]),
                Property::BorderStyles([BorderStyle::None; 4]),
                Property::BorderTopStyle(BorderStyle::None),
                Property::BorderRightStyle(BorderStyle::None),
                Property::BorderBottomStyle(BorderStyle::None),
                Property::BorderLeftStyle(BorderStyle::None),
            ]
        );
        assert!(parse_declarations(
            "border-style:initial solid; border-style:inherit solid; border-top-style:unset solid; border-right-style:revert; border-bottom-style:initially; border-left-style:revert-layer;"
        )
        .is_empty());
    }

    #[test]
    fn parses_inherit_for_border_style_properties_only() {
        assert_eq!(
            parse_declarations(
                "border-style:InHeRiT; border-top-style:inherit; border-right-style:INHERIT; border-bottom-style:Inherit; border-left-style:inherit;"
            ),
            [
                Property::BorderStylesInherit,
                Property::BorderTopStyleInherit,
                Property::BorderRightStyleInherit,
                Property::BorderBottomStyleInherit,
                Property::BorderLeftStyleInherit,
            ]
        );
        assert!(parse_declarations(
            "border-style:inherit solid; border-top-style:inherit solid; border-right-style:revert; border-bottom-style:initially;"
        )
        .is_empty());
    }

    #[test]
    fn parses_initial_and_unset_for_border_width_properties_only() {
        assert_eq!(
            parse_declarations(
                "border-width:INITIAL; border-width:UnSeT; border-top-width:INITIAL; border-right-width:unset; border-bottom-width:initial; border-left-width:UNSET;"
            ),
            [
                Property::BorderWidths([3.0; 4]),
                Property::BorderWidths([3.0; 4]),
                Property::BorderTopWidth(SpacingLength::Absolute(3.0)),
                Property::BorderRightWidth(SpacingLength::Absolute(3.0)),
                Property::BorderBottomWidth(SpacingLength::Absolute(3.0)),
                Property::BorderLeftWidth(SpacingLength::Absolute(3.0)),
            ]
        );
        assert!(parse_declarations(
            "border-width:initial 2px; border-width:inherit 2px; border-top-width:unset 1px; border-right-width:revert; border-bottom-width:initially; border-left-width:revert-layer;"
        )
        .is_empty());
    }

    #[test]
    fn parses_inherit_for_border_width_properties_only() {
        assert_eq!(
            parse_declarations(
                "border-width:InHeRiT; border-top-width:inherit; border-right-width:INHERIT; border-bottom-width:Inherit; border-left-width:inherit;"
            ),
            [
                Property::BorderWidthsInherit,
                Property::BorderTopWidthInherit,
                Property::BorderRightWidthInherit,
                Property::BorderBottomWidthInherit,
                Property::BorderLeftWidthInherit,
            ]
        );
        assert!(parse_declarations(
            "border-width:inherit 2px; border-top-width:inherit 2px; border-right-width:revert; border-bottom-width:initially;"
        )
        .is_empty());
    }

    #[test]
    fn parses_inherit_for_border_color_properties_only() {
        assert_eq!(
            parse_declarations(
                "border-color:InHeRiT; border-top-color:inherit; border-right-color:INHERIT; border-bottom-color:inherit; border-left-color:inherit;"
            ),
            [
                Property::BorderColorInherit,
                Property::BorderTopColorInherit,
                Property::BorderRightColorInherit,
                Property::BorderBottomColorInherit,
                Property::BorderLeftColorInherit,
            ]
        );
        assert!(parse_declarations(
            "border-color:inherit red; border-right-color:inherit red; border-width:inherit 2px; border-style:inherit solid;"
        )
        .is_empty());
    }

    #[test]
    fn rejects_invalid_border_color_lists_atomically() {
        assert!(parse_declarations(
            "border-color:; border-color: red blue green black white; border-color: rgb(1, 2, 3; border-color: red invalid; border-color: currentColor blue red invalid;"
        )
        .is_empty());
    }

    #[test]
    fn parses_hidden_border_style_and_rejects_duplicate_shorthand_styles() {
        assert_eq!(
            parse_declarations(
                "border-style: HIDDEN; border: hidden; border: 2px HiDdEn blue; border: hidden solid; border: solid hidden;"
            ),
            [
                Property::BorderStyles([BorderStyle::Hidden; 4]),
                Property::BorderWidths([3.0; 4]),
                Property::BorderStyles([BorderStyle::Hidden; 4]),
                Property::BorderColor([None; 4]),
                Property::BorderWidths([2.0; 4]),
                Property::BorderStyles([BorderStyle::Hidden; 4]),
                Property::BorderColor([Some(Color::rgb(0, 0, 255)); 4]),
            ]
        );
    }

    #[test]
    fn parses_initial_and_unset_for_border_shorthands_only() {
        assert_eq!(
            parse_declarations(
                "border:INITIAL; border:UnSeT; border-top:initial; border-right:UNSET; border-bottom:initial; border-left:unset;"
            ),
            [
                Property::BorderWidths([3.0; 4]),
                Property::BorderStyles([BorderStyle::None; 4]),
                Property::BorderColor([None; 4]),
                Property::BorderWidths([3.0; 4]),
                Property::BorderStyles([BorderStyle::None; 4]),
                Property::BorderColor([None; 4]),
                Property::BorderTopWidth(SpacingLength::Absolute(3.0)),
                Property::BorderTopStyle(BorderStyle::None),
                Property::BorderTopColor(None),
                Property::BorderRightWidth(SpacingLength::Absolute(3.0)),
                Property::BorderRightStyle(BorderStyle::None),
                Property::BorderRightColor(None),
                Property::BorderBottomWidth(SpacingLength::Absolute(3.0)),
                Property::BorderBottomStyle(BorderStyle::None),
                Property::BorderBottomColor(None),
                Property::BorderLeftWidth(SpacingLength::Absolute(3.0)),
                Property::BorderLeftStyle(BorderStyle::None),
                Property::BorderLeftColor(None),
            ]
        );
        assert!(parse_declarations(
            "border:initial solid; border-top:unset red; border-right:revert; border-bottom:initially; border-left:revert-layer;"
        )
        .is_empty());
    }

    #[test]
    fn parses_inherit_for_border_shorthands_only() {
        assert_eq!(
            parse_declarations(
                "border:InHeRiT; border-top:inherit; border-right:INHERIT; border-bottom:Inherit; border-left:inherit;"
            ),
            [
                Property::BorderInherit,
                Property::BorderTopInherit,
                Property::BorderRightInherit,
                Property::BorderBottomInherit,
                Property::BorderLeftInherit,
            ]
        );
        assert!(parse_declarations(
            "border:inherit solid; border-top:inherit red; border-right:initially; border-bottom:revert; border-left:revert-layer; border-image:inherit;"
        )
        .is_empty());
    }

    #[test]
    fn expands_border_style_values_and_parses_each_side_longhand() {
        assert_eq!(
            parse_declarations(
                "border-style: none; border-style: hidden solid; border-style: solid hidden none; border-style: none hidden solid hidden; border-top-style: SOLID; border-right-style: HiDdEn; border-bottom-style: none; border-left-style: sOlId; border-style: solid hidden none solid hidden;"
            ),
            [
                Property::BorderStyles([BorderStyle::None; 4]),
                Property::BorderStyles([
                    BorderStyle::Hidden,
                    BorderStyle::Solid,
                    BorderStyle::Hidden,
                    BorderStyle::Solid,
                ]),
                Property::BorderStyles([
                    BorderStyle::Solid,
                    BorderStyle::Hidden,
                    BorderStyle::None,
                    BorderStyle::Hidden,
                ]),
                Property::BorderStyles([
                    BorderStyle::None,
                    BorderStyle::Hidden,
                    BorderStyle::Solid,
                    BorderStyle::Hidden,
                ]),
                Property::BorderTopStyle(BorderStyle::Solid),
                Property::BorderRightStyle(BorderStyle::Hidden),
                Property::BorderBottomStyle(BorderStyle::None),
                Property::BorderLeftStyle(BorderStyle::Solid),
            ]
        );
        assert_eq!(
            parse_declarations(
                "border-style:; border-style: dashed; border-style: none solid hidden none solid; border-left-style: dashed;"
            ),
            []
        );
    }

    #[test]
    fn parses_standard_border_width_keywords_and_four_side_expansion() {
        assert_eq!(
            parse_declarations(
                "border-width: thin medium thick 0; border-top-width: THIN; border-right-width: MEDIUM; border-bottom-width: ThIcK; border-left-width: hairline;"
            ),
            [
                Property::BorderWidths([1.0, 3.0, 5.0, 0.0]),
                Property::BorderTopWidth(SpacingLength::Absolute(1.0)),
                Property::BorderRightWidth(SpacingLength::Absolute(3.0)),
                Property::BorderBottomWidth(SpacingLength::Absolute(5.0)),
            ]
        );
    }

    #[test]
    fn parses_supported_per_side_border_widths_and_ignores_invalid_values() {
        assert_eq!(
            parse_declarations(
                "border-top-width: 1px; border-right-width: 2PX; border-bottom-width: 0; border-left-width: -1px; border-top-width: hairline; border-right-width: 4%;"
            ),
            [
                Property::BorderTopWidth(SpacingLength::Absolute(1.0)),
                Property::BorderRightWidth(SpacingLength::Absolute(2.0)),
                Property::BorderBottomWidth(SpacingLength::Absolute(0.0)),
            ]
        );
    }

    #[test]
    fn parses_font_relative_border_widths_and_expands_shorthands() {
        assert_eq!(
            parse_declarations(
                "border-width: 1EM 2Rem 3em 4REM; border-top-width: 1.5em; border-right-width: 2rem; border: 2em solid red; border-bottom: 3rem solid blue;"
            ),
            [
                Property::BorderTopWidth(SpacingLength::Em(1.0)),
                Property::BorderRightWidth(SpacingLength::Rem(2.0)),
                Property::BorderBottomWidth(SpacingLength::Em(3.0)),
                Property::BorderLeftWidth(SpacingLength::Rem(4.0)),
                Property::BorderTopWidth(SpacingLength::Em(1.5)),
                Property::BorderRightWidth(SpacingLength::Rem(2.0)),
                Property::BorderTopWidth(SpacingLength::Em(2.0)),
                Property::BorderRightWidth(SpacingLength::Em(2.0)),
                Property::BorderBottomWidth(SpacingLength::Em(2.0)),
                Property::BorderLeftWidth(SpacingLength::Em(2.0)),
                Property::BorderStyles([BorderStyle::Solid; 4]),
                Property::BorderColor([Some(Color::rgb(255, 0, 0)); 4]),
                Property::BorderBottomWidth(SpacingLength::Rem(3.0)),
                Property::BorderBottomStyle(BorderStyle::Solid),
                Property::BorderBottomColor(Some(Color::rgb(0, 0, 255))),
            ]
        );
        assert!(parse_declarations(
            "border-width: -1em; border-top-width: -1rem; border: -2em solid red; border-bottom: -3rem solid blue;"
        )
        .is_empty());
    }

    #[test]
    fn parses_border_shorthand_components_in_any_order_with_initial_resets() {
        assert_eq!(
            parse_declarations(
                "border: rgb(1, 2, 3) solid 2px; border: currentColor 0; border: solid; border: red; border: THIN solid red; border: medium solid blue; border: thick solid currentColor;"
            ),
            [
                Property::BorderWidths([2.0; 4]),
                Property::BorderStyles([BorderStyle::Solid; 4]),
                Property::BorderColor([Some(Color::rgb(1, 2, 3)); 4]),
                Property::BorderWidths([0.0; 4]),
                Property::BorderStyles([BorderStyle::None; 4]),
                Property::BorderColor([None; 4]),
                Property::BorderWidths([3.0; 4]),
                Property::BorderStyles([BorderStyle::Solid; 4]),
                Property::BorderColor([None; 4]),
                Property::BorderWidths([3.0; 4]),
                Property::BorderStyles([BorderStyle::None; 4]),
                Property::BorderColor([Some(Color::rgb(255, 0, 0)); 4]),
                Property::BorderWidths([1.0; 4]),
                Property::BorderStyles([BorderStyle::Solid; 4]),
                Property::BorderColor([Some(Color::rgb(255, 0, 0)); 4]),
                Property::BorderWidths([3.0; 4]),
                Property::BorderStyles([BorderStyle::Solid; 4]),
                Property::BorderColor([Some(Color::rgb(0, 0, 255)); 4]),
                Property::BorderWidths([5.0; 4]),
                Property::BorderStyles([BorderStyle::Solid; 4]),
                Property::BorderColor([None; 4]),
            ]
        );
    }

    #[test]
    fn parses_css_ui_outline_subset_and_resets_shorthand_components() {
        assert_eq!(
            parse_declarations(
                "outline: red; outline: solid; outline: 2px solid currentColor; outline-width: thin; outline-width: medium; outline-width: thick; outline-width: 0; outline-color: currentColor; outline-style: none; outline-style: solid;"
            ),
            [
                Property::OutlineShorthand(OutlineShorthandValue {
                    width: OutlineLengthValue::Absolute(3.0),
                    style: OutlineStyle::None,
                    color: Some(Color::rgb(255, 0, 0)),
                }),
                Property::OutlineShorthand(OutlineShorthandValue {
                    width: OutlineLengthValue::Absolute(3.0),
                    style: OutlineStyle::Solid,
                    color: None,
                }),
                Property::OutlineShorthand(OutlineShorthandValue {
                    width: OutlineLengthValue::Absolute(2.0),
                    style: OutlineStyle::Solid,
                    color: None,
                }),
                Property::OutlineWidth(OutlineLengthValue::Absolute(1.0)),
                Property::OutlineWidth(OutlineLengthValue::Absolute(3.0)),
                Property::OutlineWidth(OutlineLengthValue::Absolute(5.0)),
                Property::OutlineWidth(OutlineLengthValue::Absolute(0.0)),
                Property::OutlineColor(None),
                Property::OutlineStyle(OutlineStyle::None),
                Property::OutlineStyle(OutlineStyle::Solid),
            ]
        );
    }

    #[test]
    fn parses_font_relative_and_calculated_outline_lengths_with_bounds() {
        assert_eq!(
            parse_declarations(
                "outline-width:1EM;outline-offset:-1REM;outline:calc(1em + 2px) solid red;outline:blue calc(1rem - 3px) solid;"
            )
            .len(),
            4
        );

        for invalid in [
            "outline-width:calc(1em+2px);",
            "outline-width:calc(calc(1em + 2px));",
            "outline-offset:calc(1px * 2);",
            "outline:calc(1% + 2px) solid red;",
        ] {
            assert!(parse_declarations(invalid).is_empty(), "{invalid}");
        }

        let maximum_terms = format!("outline-width:calc({});", ["1em"; 20].join(" + "));
        assert_eq!(parse_declarations(&maximum_terms).len(), 1);
        let too_many_terms = format!("outline-width:calc({});", ["1em"; 21].join(" + "));
        assert!(parse_declarations(&too_many_terms).is_empty());
    }

    #[test]
    fn parses_outline_style_initial_and_unset_as_longhand_resets() {
        assert_eq!(
            parse_declarations(
                "outline-style:none; outline-style:solid; outline-style:INITIAL; outline-style:UnSeT; outline-style:initially; outline-style:unset solid; outline-style:inherit solid;"
            ),
            [
                Property::OutlineStyle(OutlineStyle::None),
                Property::OutlineStyle(OutlineStyle::Solid),
                Property::OutlineStyle(OutlineStyle::None),
                Property::OutlineStyle(OutlineStyle::None),
            ]
        );
    }

    #[test]
    fn parses_initial_and_unset_for_remaining_outline_properties() {
        assert_eq!(
            parse_declarations(
                "outline-color:INITIAL; outline-color:UnSeT; outline-width:INITIAL; outline-width:UnSeT; outline-offset:INITIAL; outline-offset:UnSeT; outline:INITIAL; outline:UnSeT;"
            ),
            [
                Property::OutlineColor(None),
                Property::OutlineColor(None),
                Property::OutlineWidth(OutlineLengthValue::Absolute(3.0)),
                Property::OutlineWidth(OutlineLengthValue::Absolute(3.0)),
                Property::OutlineOffset(OutlineLengthValue::Absolute(0.0)),
                Property::OutlineOffset(OutlineLengthValue::Absolute(0.0)),
                Property::OutlineWidth(OutlineLengthValue::Absolute(3.0)),
                Property::OutlineStyle(OutlineStyle::None),
                Property::OutlineColor(None),
                Property::OutlineWidth(OutlineLengthValue::Absolute(3.0)),
                Property::OutlineStyle(OutlineStyle::None),
                Property::OutlineColor(None),
            ]
        );
        assert!(parse_declarations(
            "outline-color:initially; outline-color:unset red; outline-color:revert; outline-width:unset 3px; outline-offset:unset 2px; outline-offset:revert; outline:initial solid; outline:revert-layer;"
        )
        .is_empty());
    }

    #[test]
    fn parses_exact_css_wide_inherit_for_outline_properties() {
        assert_eq!(
            parse_declarations(
                "outline:InHeRiT; outline-color:INHERIT; outline-style:inherit; outline-width:Inherit; outline-offset:inherit;"
            ),
            [
                Property::OutlineInherit,
                Property::OutlineColorInherit,
                Property::OutlineStyleInherit,
                Property::OutlineWidthInherit,
                Property::OutlineOffsetInherit,
            ]
        );
        assert!(parse_declarations(
            "outline:inherit solid; outline-color:inherit red; outline-style:inherit solid; outline-width:inherit 2px; outline-offset:inherit 2px;"
        )
        .is_empty());
    }

    #[test]
    fn parses_css_ui_caret_color_values_and_rejects_unsupported_values() {
        assert_eq!(
            parse_declarations(
                "caret-color:auto; caret-color:currentColor; caret-color:RED; caret-color:#123456"
            ),
            [
                Property::CaretColor(CaretColor::Auto),
                Property::CaretColor(CaretColor::CurrentColor),
                Property::CaretColor(CaretColor::Specified(Color::rgb(255, 0, 0))),
                Property::CaretColor(CaretColor::Specified(Color::rgb(18, 52, 86))),
            ]
        );
        assert!(parse_declarations("caret-color:blink; caret-color:2px").is_empty());
    }

    #[test]
    fn parses_bounded_signed_css_ui_outline_offsets() {
        assert_eq!(
            parse_declarations(
                "outline-offset: 2px; outline-offset: -4px; outline-offset: 0; outline-offset: +1px;"
            ),
            [
                Property::OutlineOffset(OutlineLengthValue::Absolute(2.0)),
                Property::OutlineOffset(OutlineLengthValue::Absolute(-4.0)),
                Property::OutlineOffset(OutlineLengthValue::Absolute(0.0)),
                Property::OutlineOffset(OutlineLengthValue::Absolute(1.0)),
            ]
        );
        assert_eq!(parse_declarations("outline-offset: 2em;").len(), 1);
        assert!(
            parse_declarations(
                "outline-offset: -4097px; outline-offset: 4097px; outline-offset: auto;"
            )
            .is_empty()
        );
    }

    #[test]
    fn rejects_unsupported_or_unbounded_outline_components_atomically() {
        assert!(parse_declarations(
            "outline: hidden; outline: dashed; outline-style: dotted; outline-width: -1px; outline-width: 4097px;"
        )
        .is_empty());
    }

    #[test]
    fn parses_each_border_side_shorthand_in_any_order_with_initial_resets() {
        assert_eq!(
            parse_declarations(
                "border-top: rgb(1, 2, 3) solid 2px; border-right: currentColor 0; border-bottom: solid; border-left: red;"
            ),
            [
                Property::BorderTopWidth(SpacingLength::Absolute(2.0)),
                Property::BorderTopStyle(BorderStyle::Solid),
                Property::BorderTopColor(Some(Color::rgb(1, 2, 3))),
                Property::BorderRightWidth(SpacingLength::Absolute(0.0)),
                Property::BorderRightStyle(BorderStyle::None),
                Property::BorderRightColor(None),
                Property::BorderBottomWidth(SpacingLength::Absolute(3.0)),
                Property::BorderBottomStyle(BorderStyle::Solid),
                Property::BorderBottomColor(None),
                Property::BorderLeftWidth(SpacingLength::Absolute(3.0)),
                Property::BorderLeftStyle(BorderStyle::None),
                Property::BorderLeftColor(Some(Color::rgb(255, 0, 0))),
            ]
        );
    }

    #[test]
    fn rejects_invalid_or_duplicate_border_side_shorthand_components_atomically() {
        assert!(parse_declarations(
            "border-top:; border-right: 1px 2px solid; border-bottom: solid none; border-left: red blue; border-top: dashed; border-right: -1px solid; border-bottom: rgb(1, 2, 3;"
        )
        .is_empty());
    }

    #[test]
    fn rejects_invalid_or_duplicate_border_shorthand_components_atomically() {
        assert!(parse_declarations(
            "border: 1px 2px solid; border: solid none; border: red blue; border: -1px solid; border: hairline solid; border: rgb(1, 2, 3;"
        )
        .is_empty());
    }

    #[test]
    fn parses_circular_elliptical_and_percentage_border_radii() {
        assert_eq!(
            parse_declarations(
                "border-radius: 0; border-radius: 12PX; border-radius: 1px 2px; border-radius: 1px 2px 3px; border-radius: 1px 2px 3px 4px; border-radius: 1px 2px 3px 4px 5px; border-radius: 8px / 4px; border-radius: 50%; border-radius: -1px; border-radius: infinitypx; border-radius: 1px / 2px / 3px; border-radius: 1px 2px 3px 4px / 5px 6px 7px 8px; border-top-left-radius: 5px; border-top-right-radius: 6px 7%; border-bottom-right-radius: 8%; border-bottom-left-radius: 9px 10px; border-top-left-radius: 1px 2px 3px;"
            ),
            [
                Property::BorderRadius([px(0.0); 4]),
                Property::BorderRadius([px(12.0); 4]),
                Property::BorderRadius([px(1.0), px(2.0), px(1.0), px(2.0)]),
                Property::BorderRadius([px(1.0), px(2.0), px(3.0), px(2.0)]),
                Property::BorderRadius([px(1.0), px(2.0), px(3.0), px(4.0)]),
                Property::BorderRadius(
                    [pair(LengthPercentage::Length(8.0), LengthPercentage::Length(4.0)); 4]
                ),
                Property::BorderRadius(
                    [pair(
                        LengthPercentage::Percentage(50.0),
                        LengthPercentage::Percentage(50.0)
                    ); 4]
                ),
                Property::BorderRadius([
                    pair(LengthPercentage::Length(1.0), LengthPercentage::Length(5.0)),
                    pair(LengthPercentage::Length(2.0), LengthPercentage::Length(6.0)),
                    pair(LengthPercentage::Length(3.0), LengthPercentage::Length(7.0)),
                    pair(LengthPercentage::Length(4.0), LengthPercentage::Length(8.0)),
                ]),
                Property::BorderTopLeftRadius(px(5.0)),
                Property::BorderTopRightRadius(pair(
                    LengthPercentage::Length(6.0),
                    LengthPercentage::Percentage(7.0),
                )),
                Property::BorderBottomRightRadius(pair(
                    LengthPercentage::Percentage(8.0),
                    LengthPercentage::Percentage(8.0),
                )),
                Property::BorderBottomLeftRadius(pair(
                    LengthPercentage::Length(9.0),
                    LengthPercentage::Length(10.0),
                )),
            ]
        );
    }

    #[test]
    fn parses_font_relative_border_radii() {
        let declarations = parse_declarations(
            "border-radius: 1em 2REM / 3em 4rem; border-top-left-radius: 5em 6rem; border-bottom-right-radius: 7rem;",
        );

        assert_eq!(
            declarations,
            [
                Property::BorderRadius([
                    parsed_pair(RadiusComponent::Em(1.0), RadiusComponent::Em(3.0)),
                    parsed_pair(RadiusComponent::Rem(2.0), RadiusComponent::Rem(4.0)),
                    parsed_pair(RadiusComponent::Em(1.0), RadiusComponent::Em(3.0)),
                    parsed_pair(RadiusComponent::Rem(2.0), RadiusComponent::Rem(4.0)),
                ]),
                Property::BorderTopLeftRadius(parsed_pair(
                    RadiusComponent::Em(5.0),
                    RadiusComponent::Rem(6.0),
                )),
                Property::BorderBottomRightRadius(parsed_pair(
                    RadiusComponent::Rem(7.0),
                    RadiusComponent::Rem(7.0),
                )),
            ]
        );
        assert!(parse_declarations(
            "border-radius: -1em; border-top-left-radius: -2rem 3em; border-bottom-right-radius: 1rem -2em;"
        )
        .is_empty());
    }

    #[test]
    fn parses_border_radius_calculations_with_internal_whitespace() {
        let calculation = |absolute_px, element_font_scale, root_font_scale| {
            RadiusComponent::Calculation(RelativeLengthCalculation {
                absolute_px,
                element_font_scale,
                root_font_scale,
            })
        };
        assert_eq!(
            parse_declarations(
                "border-radius: calc(1em + 2px) 2rem / calc(1rem + 3px) 4em; border-top-left-radius: calc(2em + 1px) calc(3rem + 4px); border-top-right-radius: CALC(5EM + 6px) calc(7rem - 8px); border-bottom-right-radius: calc(1em + 2px); border-bottom-left-radius: calc(1pc + 8px);",
            ),
            [
                Property::BorderRadius([
                    parsed_pair(calculation(2.0, 1.0, 0.0), calculation(3.0, 0.0, 1.0)),
                    parsed_pair(RadiusComponent::Rem(2.0), RadiusComponent::Em(4.0)),
                    parsed_pair(calculation(2.0, 1.0, 0.0), calculation(3.0, 0.0, 1.0)),
                    parsed_pair(RadiusComponent::Rem(2.0), RadiusComponent::Em(4.0)),
                ]),
                Property::BorderTopLeftRadius(parsed_pair(
                    calculation(1.0, 2.0, 0.0),
                    calculation(4.0, 0.0, 3.0),
                )),
                Property::BorderTopRightRadius(parsed_pair(
                    calculation(6.0, 5.0, 0.0),
                    calculation(-8.0, 0.0, 7.0),
                )),
                Property::BorderBottomRightRadius(parsed_pair(
                    calculation(2.0, 1.0, 0.0),
                    calculation(2.0, 1.0, 0.0),
                )),
                Property::BorderBottomLeftRadius(parsed_pair(
                    RadiusComponent::Length(24.0),
                    RadiusComponent::Length(24.0),
                )),
            ]
        );

        for invalid in [
            "border-radius: calc(1% + 2px);",
            "border-top-left-radius: calc(calc(1em + 2px));",
            "border-radius: calc(1em + 2px;",
            "border-radius: 1px / 2px / 3px;",
            "border-radius: calc(1em + 2px / 4px);",
            "border-radius: calc(1px * 2);",
        ] {
            assert!(parse_declarations(invalid).is_empty(), "{invalid}");
        }

        let too_many_terms = format!("border-radius: calc({});", ["1px"; 21].join(" + "));
        assert!(parse_declarations(&too_many_terms).is_empty());

        let maximum_terms = format!("border-radius: calc({});", ["1px"; 20].join(" + "));
        assert_eq!(parse_declarations(&maximum_terms).len(), 1);

        let too_many_relative_terms = format!("border-radius: calc({});", ["1em"; 21].join(" + "));
        assert!(parse_declarations(&too_many_relative_terms).is_empty());

        let maximum_relative_terms = format!("border-radius: calc({});", ["1em"; 20].join(" + "));
        assert_eq!(
            parse_declarations(&maximum_relative_terms),
            [Property::BorderRadius(
                [parsed_pair(calculation(0.0, 20.0, 0.0), calculation(0.0, 20.0, 0.0),); 4]
            )]
        );
    }

    #[test]
    fn parses_initial_and_unset_for_border_radii_only() {
        assert_eq!(
            parse_declarations(
                "border-radius:INITIAL; border-radius:UnSeT; border-top-left-radius:INITIAL; border-top-right-radius:UnSeT; border-bottom-right-radius:initial; border-bottom-left-radius:unset;"
            ),
            [
                Property::BorderRadius([RadiusPairValue::ZERO; 4]),
                Property::BorderRadius([RadiusPairValue::ZERO; 4]),
                Property::BorderTopLeftRadius(RadiusPairValue::ZERO),
                Property::BorderTopRightRadius(RadiusPairValue::ZERO),
                Property::BorderBottomRightRadius(RadiusPairValue::ZERO),
                Property::BorderBottomLeftRadius(RadiusPairValue::ZERO),
            ]
        );
        assert!(parse_declarations(
            "border-radius:initial 1px; border-top-left-radius:unset 1px; border-top-right-radius:revert; border-bottom-right-radius:initially; border-radius:inherit 1px;"
        )
        .is_empty());
    }

    #[test]
    fn parses_inherit_for_border_radii_only() {
        assert_eq!(
            parse_declarations(
                "border-radius:InHeRiT; border-top-left-radius:inherit; border-top-right-radius:INHERIT; border-bottom-right-radius:Inherit; border-bottom-left-radius:inherit;"
            ),
            [
                Property::BorderRadiusInherit,
                Property::BorderTopLeftRadiusInherit,
                Property::BorderTopRightRadiusInherit,
                Property::BorderBottomRightRadiusInherit,
                Property::BorderBottomLeftRadiusInherit,
            ]
        );
        assert!(parse_declarations(
            "border-radius:inherit 2px; border-top-left-radius:inherit 2px; border-top-right-radius:revert; border-bottom-right-radius:initially;"
        )
        .is_empty());
    }

    fn pair(horizontal: LengthPercentage, vertical: LengthPercentage) -> RadiusPairValue {
        parsed_pair(radius_component(horizontal), radius_component(vertical))
    }

    fn parsed_pair(horizontal: RadiusComponent, vertical: RadiusComponent) -> RadiusPairValue {
        RadiusPairValue::new(horizontal, vertical)
    }

    fn radius_component(value: LengthPercentage) -> RadiusComponent {
        match value {
            LengthPercentage::Length(value) => RadiusComponent::Length(value),
            LengthPercentage::Percentage(value) => RadiusComponent::Percentage(value),
        }
    }

    fn px(value: f32) -> RadiusPairValue {
        pair(
            LengthPercentage::Length(value),
            LengthPercentage::Length(value),
        )
    }

    #[test]
    fn parses_bounded_vertical_align_keywords() {
        assert_eq!(
            parse_declarations("vertical-align:TOP; vertical-align:bottom; vertical-align:middle;"),
            [
                Property::VerticalAlign(VerticalAlign::Top),
                Property::VerticalAlign(VerticalAlign::Bottom),
            ]
        );
    }

    #[test]
    fn parses_box_sizing_keywords_and_ignores_unsupported_values() {
        assert_eq!(
            parse_declarations(
                "box-sizing: BORDER-BOX; box-sizing: content-box; box-sizing: padding-box;"
            ),
            [
                Property::BoxSizing(BoxSizing::BorderBox),
                Property::BoxSizing(BoxSizing::ContentBox),
            ]
        );
    }

    #[test]
    fn parses_object_fit_values_and_ignores_unsupported_values() {
        assert_eq!(
            parse_declarations(
                "object-fit: CONTAIN; object-fit: fill; object-fit: cover; object-fit: none; object-fit: SCALE-DOWN; object-fit: unsupported;"
            ),
            [
                Property::ObjectFit(ObjectFit::Contain),
                Property::ObjectFit(ObjectFit::Fill),
                Property::ObjectFit(ObjectFit::Cover),
                Property::ObjectFit(ObjectFit::None),
                Property::ObjectFit(ObjectFit::ScaleDown),
            ]
        );
    }

    #[test]
    fn parses_object_position_percentages_and_keywords_and_ignores_other_forms() {
        assert_eq!(
            parse_declarations(
                "object-position: 50%; object-position: 50% 50%; object-position: 12.5% 100%; object-position: -100% 200%; object-position: 3.4028235e38% 50%; object-position: left; object-position: RIGHT; object-position: top; object-position: bottom; object-position: center; object-position: left top; object-position: top left; object-position: right bottom; object-position: bottom right; object-position: center left; object-position: left center; object-position: center top; object-position: top center; object-position: center center; object-position: left 20%; object-position: CENTER 20%; object-position: 20% TOP; object-position: 20% center; object-position: left -50%; object-position: 150% bottom; object-position: left right; object-position: top bottom; object-position: top 20%; object-position: 20% left; object-position: calc(50%) 50%; object-position: 0% 50% 100%; object-position: NaN% 0%; object-position: Infinity% 50%;"
            ),
            [
                Property::ObjectPosition(ObjectPosition::new(50.0, 50.0)),
                Property::ObjectPosition(ObjectPosition::new(50.0, 50.0)),
                Property::ObjectPosition(ObjectPosition::new(12.5, 100.0)),
                Property::ObjectPosition(ObjectPosition::new(-100.0, 200.0)),
                Property::ObjectPosition(ObjectPosition::new(f32::MAX, 50.0)),
                Property::ObjectPosition(ObjectPosition::new(0.0, 50.0)),
                Property::ObjectPosition(ObjectPosition::new(100.0, 50.0)),
                Property::ObjectPosition(ObjectPosition::new(50.0, 0.0)),
                Property::ObjectPosition(ObjectPosition::new(50.0, 100.0)),
                Property::ObjectPosition(ObjectPosition::CENTER),
                Property::ObjectPosition(ObjectPosition::new(0.0, 0.0)),
                Property::ObjectPosition(ObjectPosition::new(0.0, 0.0)),
                Property::ObjectPosition(ObjectPosition::new(100.0, 100.0)),
                Property::ObjectPosition(ObjectPosition::new(100.0, 100.0)),
                Property::ObjectPosition(ObjectPosition::new(0.0, 50.0)),
                Property::ObjectPosition(ObjectPosition::new(0.0, 50.0)),
                Property::ObjectPosition(ObjectPosition::new(50.0, 0.0)),
                Property::ObjectPosition(ObjectPosition::new(50.0, 0.0)),
                Property::ObjectPosition(ObjectPosition::CENTER),
                Property::ObjectPosition(ObjectPosition::new(0.0, 20.0)),
                Property::ObjectPosition(ObjectPosition::new(50.0, 20.0)),
                Property::ObjectPosition(ObjectPosition::new(20.0, 0.0)),
                Property::ObjectPosition(ObjectPosition::new(20.0, 50.0)),
                Property::ObjectPosition(ObjectPosition::new(0.0, -50.0)),
                Property::ObjectPosition(ObjectPosition::new(150.0, 100.0)),
            ]
        );
    }

    #[test]
    fn parses_object_position_pixel_lengths_and_unitless_zero() {
        use LengthPercentage::{Length, Percentage};

        assert_eq!(
            parse_declarations(
                "object-position: 12px; object-position: 0; object-position: -0; object-position: 12px 8px; object-position: -4px -6px; object-position: left 8px; object-position: right 0; object-position: 8px top; object-position: 0 bottom; object-position: center 8px; object-position: 8px center; object-position: 50% 8px; object-position: 8px 50%; object-position: 1; object-position: 1em 2px; object-position: 2px 1vw; object-position: calc(2px) 0; object-position: calc(1px + 1px) 0; object-position: top 8px; object-position: 8px left; object-position: left 8px 4px;"
            ),
            [
                Property::ObjectPosition(ObjectPosition::from_components(
                    Length(12.0),
                    Percentage(50.0),
                )),
                Property::ObjectPosition(ObjectPosition::from_components(
                    Length(0.0),
                    Percentage(50.0),
                )),
                Property::ObjectPosition(ObjectPosition::from_components(
                    Length(-0.0),
                    Percentage(50.0),
                )),
                Property::ObjectPosition(ObjectPosition::from_components(
                    Length(12.0),
                    Length(8.0)
                )),
                Property::ObjectPosition(ObjectPosition::from_components(
                    Length(-4.0),
                    Length(-6.0)
                )),
                Property::ObjectPosition(ObjectPosition::from_components(
                    Percentage(0.0),
                    Length(8.0),
                )),
                Property::ObjectPosition(ObjectPosition::from_components(
                    Percentage(100.0),
                    Length(0.0),
                )),
                Property::ObjectPosition(ObjectPosition::from_components(
                    Length(8.0),
                    Percentage(0.0),
                )),
                Property::ObjectPosition(ObjectPosition::from_components(
                    Length(0.0),
                    Percentage(100.0),
                )),
                Property::ObjectPosition(ObjectPosition::from_components(
                    Percentage(50.0),
                    Length(8.0),
                )),
                Property::ObjectPosition(ObjectPosition::from_components(
                    Length(8.0),
                    Percentage(50.0),
                )),
                Property::ObjectPosition(ObjectPosition::from_components(
                    Percentage(50.0),
                    Length(8.0),
                )),
                Property::ObjectPosition(ObjectPosition::from_components(
                    Length(8.0),
                    Percentage(50.0),
                )),
            ]
        );
    }

    #[test]
    fn parses_object_position_four_value_percentage_and_pixel_edge_offsets() {
        assert_eq!(
            parse_declarations(
                "object-position: left 8px top 4px; object-position: bottom -2px right 3px; object-position: right 0 bottom 0; object-position: top 2px left 5px; object-position: right 25% bottom -50%; object-position: top 20% left 10%; object-position: right 3.4028235e38% bottom -3.4028235e38%; object-position: left 8px top; object-position: left 8px top 4px 9px; object-position: left 8px right 2px; object-position: center 8px bottom 2px; object-position: left 1em top 2px;"
            ),
            [
                Property::ObjectPosition(ObjectPosition::from_edge_offsets(8.0, 4.0, false, false)),
                Property::ObjectPosition(ObjectPosition::from_edge_offsets(3.0, -2.0, true, true)),
                Property::ObjectPosition(ObjectPosition::from_edge_offsets(0.0, 0.0, true, true)),
                Property::ObjectPosition(ObjectPosition::from_edge_offsets(5.0, 2.0, false, false)),
                Property::ObjectPosition(ObjectPosition::from_edge_positions(
                    LengthPercentage::Percentage(25.0),
                    LengthPercentage::Percentage(-50.0),
                    true,
                    true,
                )),
                Property::ObjectPosition(ObjectPosition::from_edge_positions(
                    LengthPercentage::Percentage(10.0),
                    LengthPercentage::Percentage(20.0),
                    false,
                    false,
                )),
                Property::ObjectPosition(ObjectPosition::from_edge_positions(
                    LengthPercentage::Percentage(f32::MAX),
                    LengthPercentage::Percentage(-f32::MAX),
                    true,
                    true,
                )),
            ]
        );
    }

    #[test]
    fn parses_overflow_shorthand_values_and_ignores_invalid_forms() {
        assert_eq!(
            parse_declarations(
                "overflow: HIDDEN; overflow: visible clip; overflow: auto; overflow: scroll hidden; overflow: overlay; overflow: clip visible; overflow: hidden scroll clip;"
            ),
            [
                Property::Overflow {
                    x: Overflow::Hidden,
                    y: Overflow::Hidden,
                },
                Property::Overflow {
                    x: Overflow::Visible,
                    y: Overflow::Clip,
                },
                Property::Overflow {
                    x: Overflow::Auto,
                    y: Overflow::Auto,
                },
                Property::Overflow {
                    x: Overflow::Scroll,
                    y: Overflow::Hidden,
                },
                Property::Overflow {
                    x: Overflow::Auto,
                    y: Overflow::Auto,
                },
                Property::Overflow {
                    x: Overflow::Clip,
                    y: Overflow::Visible,
                },
            ]
        );
    }

    #[test]
    fn parses_single_overflow_axis_longhands() {
        assert_eq!(
            parse_declarations(
                "overflow-x: clip; overflow-y: scroll; overflow-x: auto hidden; overflow-y: unknown;"
            ),
            [
                Property::OverflowX(Overflow::Clip),
                Property::OverflowY(Overflow::Scroll),
            ]
        );
    }

    #[test]
    fn parses_overscroll_behavior_shorthand_and_physical_longhands() {
        assert_eq!(
            parse_declarations(
                "overscroll-behavior: CONTAIN; overscroll-behavior: auto none; overscroll-behavior: inherit; overscroll-behavior: initial; overscroll-behavior: unset; overscroll-behavior: revert; overscroll-behavior: auto contain none; overscroll-behavior-x: none; overscroll-behavior-y: inherit; overscroll-behavior-x: contain auto; overscroll-behavior-inline: contain;"
            ),
            [
                Property::OverscrollBehavior {
                    x: OverscrollBehaviorValue::Value(OverscrollBehavior::Contain),
                    y: OverscrollBehaviorValue::Value(OverscrollBehavior::Contain),
                },
                Property::OverscrollBehavior {
                    x: OverscrollBehaviorValue::Value(OverscrollBehavior::Auto),
                    y: OverscrollBehaviorValue::Value(OverscrollBehavior::None),
                },
                Property::OverscrollBehavior {
                    x: OverscrollBehaviorValue::Inherit,
                    y: OverscrollBehaviorValue::Inherit,
                },
                Property::OverscrollBehavior {
                    x: OverscrollBehaviorValue::Value(OverscrollBehavior::Auto),
                    y: OverscrollBehaviorValue::Value(OverscrollBehavior::Auto),
                },
                Property::OverscrollBehavior {
                    x: OverscrollBehaviorValue::Value(OverscrollBehavior::Auto),
                    y: OverscrollBehaviorValue::Value(OverscrollBehavior::Auto),
                },
                Property::OverscrollBehavior {
                    x: OverscrollBehaviorValue::Value(OverscrollBehavior::Auto),
                    y: OverscrollBehaviorValue::Value(OverscrollBehavior::Auto),
                },
                Property::OverscrollBehaviorX(OverscrollBehaviorValue::Value(
                    OverscrollBehavior::None
                )),
                Property::OverscrollBehaviorY(OverscrollBehaviorValue::Inherit),
            ]
        );
    }

    #[test]
    fn parses_standard_scrollbar_width_values_and_ignores_extensions() {
        assert_eq!(
            parse_declarations(
                "scrollbar-width: THIN; scrollbar-width:none; scrollbar-width:auto; scrollbar-width:inherit; scrollbar-width:initial; scrollbar-width:unset; scrollbar-width:revert; scrollbar-width:revert-layer; scrollbar-width:12px; -webkit-scrollbar-width:thin;"
            ),
            [
                Property::ScrollbarWidth(ScrollbarWidthValue::Value(ScrollbarWidth::Thin)),
                Property::ScrollbarWidth(ScrollbarWidthValue::Value(ScrollbarWidth::None)),
                Property::ScrollbarWidth(ScrollbarWidthValue::Value(ScrollbarWidth::Auto)),
                Property::ScrollbarWidth(ScrollbarWidthValue::Inherit),
                Property::ScrollbarWidth(ScrollbarWidthValue::Value(ScrollbarWidth::Auto)),
                Property::ScrollbarWidth(ScrollbarWidthValue::Value(ScrollbarWidth::Auto)),
                Property::ScrollbarWidth(ScrollbarWidthValue::Value(ScrollbarWidth::Auto)),
            ]
        );
    }

    #[test]
    fn parses_two_scrollbar_colors_and_current_color() {
        assert_eq!(
            parse_declarations(
                "scrollbar-color: auto; scrollbar-color: #123456 rgb(255, 0, 128); scrollbar-color: currentColor #eeeeee; scrollbar-color: initial; scrollbar-color: inherit; scrollbar-color: unset; scrollbar-color: revert; scrollbar-color: revert-layer; scrollbar-color: red; scrollbar-color: red blue green;"
            ),
            [
                Property::ScrollbarColor(ScrollbarColorValue::Auto),
                Property::ScrollbarColor(ScrollbarColorValue::Explicit {
                    thumb: Some(Color::rgb(0x12, 0x34, 0x56)),
                    track: Some(Color::rgb(255, 0, 128)),
                }),
                Property::ScrollbarColor(ScrollbarColorValue::Explicit {
                    thumb: None,
                    track: Some(Color::rgb(0xee, 0xee, 0xee)),
                }),
                Property::ScrollbarColor(ScrollbarColorValue::Auto),
                Property::ScrollbarColor(ScrollbarColorValue::Inherit),
                Property::ScrollbarColor(ScrollbarColorValue::Inherit),
                Property::ScrollbarColor(ScrollbarColorValue::Auto),
            ]
        );
    }

    #[test]
    fn parses_visible_and_hidden_visibility_and_ignores_collapse() {
        assert_eq!(
            parse_declarations("visibility: HIDDEN; visibility: visible; visibility: collapse;"),
            [
                Property::Visibility(Visibility::Hidden),
                Property::Visibility(Visibility::Visible),
            ]
        );
    }

    #[test]
    fn parses_pointer_events_auto_and_none_and_ignores_unsupported_values() {
        assert_eq!(
            parse_declarations(
                "pointer-events: NONE; pointer-events: auto; pointer-events: bounding-box; pointer-events:visiblePainted;"
            ),
            [
                Property::PointerEvents(PointerEvents::None),
                Property::PointerEvents(PointerEvents::Auto),
            ]
        );
    }

    #[test]
    fn parses_user_select_auto_text_and_none_and_ignores_unsupported_values() {
        assert_eq!(
            parse_declarations(
                "user-select: NONE; user-select: text; user-select: auto; user-select: contain; user-select: all;"
            ),
            [
                Property::UserSelect(UserSelect::None),
                Property::UserSelect(UserSelect::Text),
                Property::UserSelect(UserSelect::Auto),
            ]
        );
    }

    #[test]
    fn parses_predefined_cursor_keywords_and_ignores_unsupported_values() {
        let keywords = [
            ("auto", Cursor::Auto),
            ("none", Cursor::None),
            ("default", Cursor::Default),
            ("context-menu", Cursor::ContextMenu),
            ("help", Cursor::Help),
            ("pointer", Cursor::Pointer),
            ("progress", Cursor::Progress),
            ("wait", Cursor::Wait),
            ("cell", Cursor::Cell),
            ("crosshair", Cursor::Crosshair),
            ("text", Cursor::Text),
            ("vertical-text", Cursor::VerticalText),
            ("alias", Cursor::Alias),
            ("copy", Cursor::Copy),
            ("move", Cursor::Move),
            ("no-drop", Cursor::NoDrop),
            ("not-allowed", Cursor::NotAllowed),
            ("grab", Cursor::Grab),
            ("grabbing", Cursor::Grabbing),
            ("e-resize", Cursor::EResize),
            ("n-resize", Cursor::NResize),
            ("ne-resize", Cursor::NeResize),
            ("nw-resize", Cursor::NwResize),
            ("s-resize", Cursor::SResize),
            ("se-resize", Cursor::SeResize),
            ("sw-resize", Cursor::SwResize),
            ("w-resize", Cursor::WResize),
            ("ew-resize", Cursor::EwResize),
            ("ns-resize", Cursor::NsResize),
            ("nesw-resize", Cursor::NeswResize),
            ("nwse-resize", Cursor::NwseResize),
            ("col-resize", Cursor::ColResize),
            ("row-resize", Cursor::RowResize),
            ("all-scroll", Cursor::AllScroll),
            ("zoom-in", Cursor::ZoomIn),
            ("zoom-out", Cursor::ZoomOut),
        ];

        for (keyword, cursor) in keywords {
            assert_eq!(
                parse_declarations(&format!("cursor: {keyword};")),
                [Property::Cursor(cursor)],
                "cursor keyword {keyword}"
            );
        }

        assert_eq!(
            parse_declarations(
                "cursor: POINTER; cursor: none; cursor: url(cursor.png), pointer; cursor: zoom-in, wait; cursor: unknown;"
            ),
            [
                Property::Cursor(Cursor::Pointer),
                Property::Cursor(Cursor::None)
            ]
        );
    }

    #[test]
    fn parses_gap_longhands_shorthand_and_ignores_unsupported_values_atomically() {
        assert_eq!(
            parse_declarations(
                "gap: 4px; gap: 1pc 6px; gap: 5px 8px; row-gap: 3px; column-gap: 2px; gap: normal; gap: 0; row-gap: -1px; column-gap: 12%; gap: 2px 3%; gap: 1px 2px 3px; gap: 25% 50%; row-gap: 125%; column-gap: -3%; row-gap: 1e39%; column-gap: NaN%; gap: 3px\x0c4px; gap: 3px\x0b4px;"
            ),
            [
                Property::GapShorthand(GapValue::Length(4.0), GapValue::Length(4.0)),
                Property::GapShorthand(GapValue::Length(16.0), GapValue::Length(6.0)),
                Property::GapShorthand(GapValue::Length(5.0), GapValue::Length(8.0)),
                Property::RowGap(GapValue::Length(3.0)),
                Property::ColumnGap(GapValue::Length(2.0)),
                Property::GapShorthand(GapValue::Length(0.0), GapValue::Length(0.0)),
                Property::GapShorthand(GapValue::Length(0.0), GapValue::Length(0.0)),
                Property::ColumnGap(GapValue::Percentage(12.0)),
                Property::GapShorthand(GapValue::Length(2.0), GapValue::Percentage(3.0)),
                Property::GapShorthand(GapValue::Percentage(25.0), GapValue::Percentage(50.0),),
                Property::RowGap(GapValue::Percentage(125.0)),
                Property::GapShorthand(GapValue::Length(3.0), GapValue::Length(4.0)),
            ]
        );

        assert_eq!(
            parse_declarations("gap: calc(1pc + 8px); row-gap: -1em; column-gap: 1e39rem;"),
            [Property::GapShorthand(
                GapValue::Length(24.0),
                GapValue::Length(24.0)
            )]
        );
    }

    #[test]
    fn parses_font_relative_flex_gaps() {
        let declarations = parse_declarations(
            "gap: 1em 2REM; row-gap: 3rem; column-gap: 4Em; gap: calc(1pc + 8px);",
        );

        assert_eq!(
            declarations,
            [
                Property::GapShorthand(GapValue::Em(1.0), GapValue::Rem(2.0)),
                Property::RowGap(GapValue::Rem(3.0)),
                Property::ColumnGap(GapValue::Em(4.0)),
                Property::GapShorthand(GapValue::Length(24.0), GapValue::Length(24.0)),
            ]
        );

        assert_eq!(
            parse_declarations(
                "gap: calc(1em + 2px) calc(2rem + 4px); row-gap: calc(3em + 4px); column-gap: CALC(1EM + 2rem - 3px + 1pc);"
            ),
            [
                Property::GapShorthand(
                    GapValue::Calculation(RelativeLengthCalculation {
                        absolute_px: 2.0,
                        element_font_scale: 1.0,
                        root_font_scale: 0.0,
                    }),
                    GapValue::Calculation(RelativeLengthCalculation {
                        absolute_px: 4.0,
                        element_font_scale: 0.0,
                        root_font_scale: 2.0,
                    }),
                ),
                Property::RowGap(GapValue::Calculation(RelativeLengthCalculation {
                    absolute_px: 4.0,
                    element_font_scale: 3.0,
                    root_font_scale: 0.0,
                })),
                Property::ColumnGap(GapValue::Calculation(RelativeLengthCalculation {
                    absolute_px: 13.0,
                    element_font_scale: 1.0,
                    root_font_scale: 2.0,
                })),
            ]
        );
        assert_eq!(
            parse_declarations("gap: calc(1em + 2px) 2rem; row-gap: calc(2rem - 1px);"),
            [
                Property::GapShorthand(
                    GapValue::Calculation(RelativeLengthCalculation {
                        absolute_px: 2.0,
                        element_font_scale: 1.0,
                        root_font_scale: 0.0,
                    }),
                    GapValue::Rem(2.0),
                ),
                Property::RowGap(GapValue::Calculation(RelativeLengthCalculation {
                    absolute_px: -1.0,
                    element_font_scale: 0.0,
                    root_font_scale: 2.0,
                })),
            ]
        );
        assert!(parse_declarations(
            "gap: calc(1em + 2px) 3px 4px; gap: calc(1em +2px); row-gap: calc(1em + 2%); column-gap: calc(calc(1em + 2px)); gap: calc(1em + 2px;"
        )
        .is_empty());

        let too_many_terms = format!("row-gap: calc({});", ["1px"; 21].join(" + "));
        assert!(parse_declarations(&too_many_terms).is_empty());

        let maximum_terms = format!("row-gap: calc({});", ["1px"; 20].join(" + "));
        assert_eq!(
            parse_declarations(&maximum_terms),
            [Property::RowGap(GapValue::Length(20.0))]
        );

        let too_many_relative_terms = format!("row-gap: calc({});", ["1em"; 21].join(" + "));
        assert!(parse_declarations(&too_many_relative_terms).is_empty());

        let maximum_relative_terms = format!("row-gap: calc({});", ["1em"; 20].join(" + "));
        assert_eq!(
            parse_declarations(&maximum_relative_terms),
            [Property::RowGap(GapValue::Calculation(
                RelativeLengthCalculation {
                    absolute_px: 0.0,
                    element_font_scale: 20.0,
                    root_font_scale: 0.0,
                }
            ))]
        );
    }

    #[test]
    fn parses_supported_flex_wrap_values_and_ignores_others() {
        assert_eq!(
            parse_declarations("flex-wrap: wrap; flex-wrap: NoWrap; flex-wrap: wrap-reverse;"),
            [
                Property::FlexWrap(FlexWrap::Wrap),
                Property::FlexWrap(FlexWrap::NoWrap),
                Property::FlexWrap(FlexWrap::WrapReverse),
            ]
        );
    }

    #[test]
    fn parses_flex_wrap_css_wide_values_as_exact_case_insensitive_keywords() {
        assert_eq!(
            parse_declarations(
                "flex-wrap: INITIAL; flex-wrap: UNSET; flex-wrap: InHeRiT; flex-wrap: nowrap; flex-wrap: wrap-reverse"
            ),
            [
                Property::FlexWrap(FlexWrap::NoWrap),
                Property::FlexWrap(FlexWrap::NoWrap),
                Property::FlexWrapInherit,
                Property::FlexWrap(FlexWrap::NoWrap),
                Property::FlexWrap(FlexWrap::WrapReverse),
            ]
        );
        assert!(parse_declarations(
            "flex-wrap: initial wrap; flex-wrap: inherit wrap; flex-wrap: unset reverse; flex-wrap: revert; flex-wrap: revert-layer"
        )
        .is_empty());
    }

    #[test]
    fn parses_signed_bounded_order_values_and_ignores_invalid_values() {
        assert_eq!(
            parse_declarations(
                "order: 0; order:+2; order:-7; order:2147483647; order:-2147483648; order:2147483648; order:-2147483649; order:1.0; order:1px; order:1 2;"
            ),
            [
                Property::Order(0),
                Property::Order(2),
                Property::Order(-7),
                Property::Order(i32::MAX),
                Property::Order(i32::MIN),
            ]
        );
        assert_eq!(
            parse_declarations("order: InHeRiT; order:INITIAL; order:unset"),
            [
                Property::OrderInherit,
                Property::Order(0),
                Property::Order(0),
            ]
        );
        assert!(
            parse_declarations(
                "order: inherit 1; order:initially; order:revert; order:revert-layer;"
            )
            .is_empty()
        );
    }

    #[test]
    fn parses_flex_flow_components_in_either_order_and_resets_omissions() {
        assert_eq!(
            parse_declarations(
                "flex-flow: row; flex-flow: ROW-REVERSE wrap; flex-flow: wrap-reverse column; flex-flow: WRAP; flex-flow: nowrap row;"
            ),
            [
                Property::FlexFlow {
                    direction: FlexDirection::Row,
                    wrap: FlexWrap::NoWrap,
                },
                Property::FlexFlow {
                    direction: FlexDirection::RowReverse,
                    wrap: FlexWrap::Wrap,
                },
                Property::FlexFlow {
                    direction: FlexDirection::Column,
                    wrap: FlexWrap::WrapReverse,
                },
                Property::FlexFlow {
                    direction: FlexDirection::Row,
                    wrap: FlexWrap::Wrap,
                },
                Property::FlexFlow {
                    direction: FlexDirection::Row,
                    wrap: FlexWrap::NoWrap,
                },
            ]
        );
    }

    #[test]
    fn parses_flex_flow_css_wide_values_as_exact_case_insensitive_keywords() {
        assert_eq!(
            parse_declarations(
                "flex-flow: INITIAL; flex-flow: unset; flex-flow: InHeRiT; flex-flow: row;"
            ),
            [
                Property::FlexFlow {
                    direction: FlexDirection::Row,
                    wrap: FlexWrap::NoWrap,
                },
                Property::FlexFlow {
                    direction: FlexDirection::Row,
                    wrap: FlexWrap::NoWrap,
                },
                Property::FlexFlowInherit,
                Property::FlexFlow {
                    direction: FlexDirection::Row,
                    wrap: FlexWrap::NoWrap,
                },
            ]
        );
        assert!(parse_declarations(
            "flex-flow: initial wrap; flex-flow: inherit row; flex-flow: unset reverse; flex-flow: initially; flex-flow: revert; flex-flow: revert-layer"
        )
        .is_empty());
    }

    #[test]
    fn parses_align_content_css_wide_values_as_exact_case_insensitive_keywords() {
        assert_eq!(
            parse_declarations(
                "align-content: INITIAL; align-content: unset; align-content: InHeRiT; align-content: center"
            ),
            [
                Property::AlignContent(AlignContent::Stretch),
                Property::AlignContent(AlignContent::Stretch),
                Property::AlignContentInherit,
                Property::AlignContent(AlignContent::Center),
            ]
        );
        assert!(parse_declarations(
            "align-content: initial center; align-content: inherit flex-start; align-content: unset reverse; align-content: initially; align-content: normal; align-content: revert; align-content: revert-layer"
        )
        .is_empty());
    }

    #[test]
    fn parses_align_self_css_wide_values_as_exact_case_insensitive_keywords() {
        assert_eq!(
            parse_declarations(
                "align-self: INITIAL; align-self: unset; align-self: InHeRiT; align-self: center"
            ),
            [
                Property::AlignSelf(AlignSelf::Auto),
                Property::AlignSelf(AlignSelf::Auto),
                Property::AlignSelfInherit,
                Property::AlignSelf(AlignSelf::Center),
            ]
        );
        assert!(parse_declarations(
            "align-self: initial center; align-self: inherit flex-start; align-self: unset reverse; align-self: initially; align-self: normal; align-self: revert; align-self: revert-layer"
        )
        .is_empty());
    }

    #[test]
    fn parses_align_items_css_wide_values_as_exact_case_insensitive_keywords() {
        assert_eq!(
            parse_declarations(
                "align-items: INITIAL; align-items: unset; align-items: InHeRiT; align-items: center"
            ),
            [
                Property::AlignItems(AlignItems::Stretch),
                Property::AlignItems(AlignItems::Stretch),
                Property::AlignItemsInherit,
                Property::AlignItems(AlignItems::Center),
            ]
        );
        assert!(parse_declarations(
            "align-items: initial center; align-items: inherit flex-start; align-items: unset reverse; align-items: initially; align-items: normal; align-items: revert; align-items: revert-layer"
        )
        .is_empty());
    }

    #[test]
    fn rejects_invalid_flex_flow_values_and_duplicate_components_atomically() {
        assert_eq!(
            parse_declarations(
                "flex-flow:; flex-flow: row row-reverse; flex-flow: nowrap wrap; flex-flow: row wrap wrap-reverse; flex-flow: row inherit; flex-flow: row-reverses; flex-flow: wrap-reverses; flex-flow: row\u{000b}wrap; flex-flow: row-reverse wrap-reverse;"
            ),
            [Property::FlexFlow {
                direction: FlexDirection::RowReverse,
                wrap: FlexWrap::WrapReverse,
            }]
        );
    }

    #[test]
    fn parses_flex_basis_auto_lengths_and_percentages() {
        assert_eq!(
            parse_declarations(
                "flex-basis: auto; flex-basis: 0; flex-basis: 0px; flex-basis: 24px; flex-basis: 10%; flex-basis: 0%; flex-basis: 125%; flex-basis: 3.4028235e38%; flex-basis: NaN%; flex-basis: -1%; flex-basis: 1e999%; flex-basis: content; flex-basis: -1px; flex-basis: 1em; flex-basis: INITIAL; flex-basis: UnSeT; flex-basis: inherit; flex-basis: InHeRiT; flex-basis: initial extra; flex-basis: inherit extra; flex-basis: unsetx;"
            ),
            [
                Property::FlexBasis(FlexBasis::Auto),
                Property::FlexBasis(FlexBasis::Length(0.0)),
                Property::FlexBasis(FlexBasis::Length(0.0)),
                Property::FlexBasis(FlexBasis::Length(24.0)),
                Property::FlexBasis(FlexBasis::Percentage(10.0)),
                Property::FlexBasis(FlexBasis::Percentage(0.0)),
                Property::FlexBasis(FlexBasis::Percentage(125.0)),
                Property::FlexBasis(FlexBasis::Percentage(f32::MAX)),
                Property::FlexBasis(FlexBasis::Auto),
                Property::FlexBasis(FlexBasis::Auto),
                Property::FlexBasisInherit,
                Property::FlexBasisInherit,
            ]
        );
    }

    #[test]
    fn parses_flex_shorthand_keywords_and_components() {
        assert_eq!(
            parse_declarations(
                "flex: initial; flex: none; flex: auto; flex: 1; flex: 2 3; flex: 4 20px; flex: 5 0 16px; flex: 24px; flex: 16px 2; flex: 30px 2 0; flex: 1 2 0; flex: 1 10px 2; flex: 1 2 25%;"
            ),
            [
                Property::FlexShorthand {
                    grow: 0.0,
                    shrink: 1.0,
                    basis: FlexBasis::Auto,
                },
                Property::FlexShorthand {
                    grow: 0.0,
                    shrink: 0.0,
                    basis: FlexBasis::Auto,
                },
                Property::FlexShorthand {
                    grow: 1.0,
                    shrink: 1.0,
                    basis: FlexBasis::Auto,
                },
                Property::FlexShorthand {
                    grow: 1.0,
                    shrink: 1.0,
                    basis: FlexBasis::Length(0.0),
                },
                Property::FlexShorthand {
                    grow: 2.0,
                    shrink: 3.0,
                    basis: FlexBasis::Length(0.0),
                },
                Property::FlexShorthand {
                    grow: 4.0,
                    shrink: 1.0,
                    basis: FlexBasis::Length(20.0),
                },
                Property::FlexShorthand {
                    grow: 5.0,
                    shrink: 0.0,
                    basis: FlexBasis::Length(16.0),
                },
                Property::FlexShorthand {
                    grow: 1.0,
                    shrink: 1.0,
                    basis: FlexBasis::Length(24.0),
                },
                Property::FlexShorthand {
                    grow: 2.0,
                    shrink: 1.0,
                    basis: FlexBasis::Length(16.0),
                },
                Property::FlexShorthand {
                    grow: 2.0,
                    shrink: 0.0,
                    basis: FlexBasis::Length(30.0),
                },
                Property::FlexShorthand {
                    grow: 1.0,
                    shrink: 2.0,
                    basis: FlexBasis::Length(0.0),
                },
                Property::FlexShorthand {
                    grow: 1.0,
                    shrink: 2.0,
                    basis: FlexBasis::Length(10.0),
                },
                Property::FlexShorthand {
                    grow: 1.0,
                    shrink: 2.0,
                    basis: FlexBasis::Percentage(25.0),
                },
            ]
        );
    }

    #[test]
    fn rejects_invalid_flex_shorthands_atomically() {
        assert_eq!(
            parse_declarations(
                "flex: 2 3 10px; flex: -1; flex: 1 2 3 4; flex: 1px 2px; flex: 1 1 content; flex: 1e999; flex: 1 -2; flex: initial 0; flex: unset 1; flex: inherit 1; flex: unset extra; flex: inherit extra; flex: unsetx; flex: 0 0 -1px; flex: 0 0 -10%; flex: 0 0 1e999%; flex: 1\u{000b}2; flex: 1 2 0;"
            ),
            [
                Property::FlexShorthand {
                    grow: 2.0,
                    shrink: 3.0,
                    basis: FlexBasis::Length(10.0),
                },
                Property::FlexShorthand {
                    grow: 1.0,
                    shrink: 2.0,
                    basis: FlexBasis::Length(0.0),
                },
            ]
        );
    }

    #[test]
    fn parses_css_wide_flex_shorthand_values() {
        assert_eq!(
            parse_declarations("flex: INITIAL; flex: UnSeT; flex: inherit; flex: InHeRiT;"),
            [
                Property::FlexShorthand {
                    grow: 0.0,
                    shrink: 1.0,
                    basis: FlexBasis::Auto,
                },
                Property::FlexShorthand {
                    grow: 0.0,
                    shrink: 1.0,
                    basis: FlexBasis::Auto,
                },
                Property::FlexShorthandInherit,
                Property::FlexShorthandInherit,
            ]
        );
    }

    #[test]
    fn parses_non_negative_flex_grow_numbers_and_ignores_invalid_values() {
        assert_eq!(
            parse_declarations(
                "flex-grow: 1; flex-grow: .5; flex-grow: 2e1; flex-grow: 0; flex-grow: -1; flex-grow: 1px; flex-grow: NaN; flex-grow: 1e999;"
            ),
            [
                Property::FlexGrow(1.0),
                Property::FlexGrow(0.5),
                Property::FlexGrow(20.0),
                Property::FlexGrow(0.0),
            ]
        );
    }

    #[test]
    fn parses_non_negative_flex_shrink_numbers_and_ignores_invalid_values() {
        assert_eq!(
            parse_declarations(
                "flex-shrink: 1; flex-shrink: .5; flex-shrink: 2e1; flex-shrink: 0; flex-shrink: -1; flex-shrink: 1px; flex-shrink: NaN; flex-shrink: 1e999;"
            ),
            [
                Property::FlexShrink(1.0),
                Property::FlexShrink(0.5),
                Property::FlexShrink(20.0),
                Property::FlexShrink(0.0),
            ]
        );
    }

    #[test]
    fn parses_css_wide_flex_grow_and_shrink_values() {
        assert_eq!(
            parse_declarations(
                "flex-grow: INITIAL; flex-grow: UnSeT; flex-grow: inherit; flex-grow: InHeRiT; flex-grow: initial extra; flex-grow: inherit extra; flex-grow: unsetx; flex-shrink: INITIAL; flex-shrink: UnSeT; flex-shrink: inherit; flex-shrink: InHeRiT; flex-shrink: initial extra; flex-shrink: inherit extra; flex-shrink: unsetx;"
            ),
            [
                Property::FlexGrow(0.0),
                Property::FlexGrow(0.0),
                Property::FlexGrowInherit,
                Property::FlexGrowInherit,
                Property::FlexShrink(1.0),
                Property::FlexShrink(1.0),
                Property::FlexShrinkInherit,
                Property::FlexShrinkInherit,
            ]
        );
    }

    #[test]
    fn parses_percentage_width_constraints_and_explicit_auto() {
        assert_eq!(
            parse_declarations(
                "width: 50%; height: auto; min-width: 25%; max-width: 75%; width: auto; min-width: -1%; max-width: NaN%;"
            ),
            [
                Property::Width(Some(LengthPercentage::Percentage(50.0))),
                Property::Height(None),
                Property::MinWidth(LengthPercentage::Percentage(25.0)),
                Property::MaxWidth(Some(LengthPercentage::Percentage(75.0))),
                Property::Width(None),
            ]
        );
    }

    #[test]
    fn invalid_length_declarations_are_ignored_atomically() {
        assert_eq!(
            parse_declarations("width: 12; padding: 1px 2px 3; height: +0; margin: -2pX;"),
            [
                Property::Height(Some(0.0)),
                Property::MarginTop(SpacingLength::Absolute(-2.0)),
                Property::MarginRight(SpacingLength::Absolute(-2.0)),
                Property::MarginBottom(SpacingLength::Absolute(-2.0)),
                Property::MarginLeft(SpacingLength::Absolute(-2.0)),
            ]
        );
    }

    #[test]
    fn parses_rem_spacing_longhands_and_box_shorthand_expansions() {
        assert_eq!(
            parse_declarations(
                "margin-top:-1REM;margin-right:2rem;margin-bottom:3Rem;margin-left:4rem;padding-top:1rem;padding-right:2rem;padding-bottom:3rem;padding-left:4rem"
            ),
            [
                Property::MarginTop(SpacingLength::Rem(-1.0)),
                Property::MarginRight(SpacingLength::Rem(2.0)),
                Property::MarginBottom(SpacingLength::Rem(3.0)),
                Property::MarginLeft(SpacingLength::Rem(4.0)),
                Property::PaddingTop(SpacingLength::Rem(1.0)),
                Property::PaddingRight(SpacingLength::Rem(2.0)),
                Property::PaddingBottom(SpacingLength::Rem(3.0)),
                Property::PaddingLeft(SpacingLength::Rem(4.0)),
            ]
        );
        for property in ["margin", "padding"] {
            for (components, expected) in [
                ("1rem", [1.0, 1.0, 1.0, 1.0]),
                ("1rem 2rem", [1.0, 2.0, 1.0, 2.0]),
                ("1rem 2rem 3rem", [1.0, 2.0, 3.0, 2.0]),
                ("1rem 2rem 3rem 4rem", [1.0, 2.0, 3.0, 4.0]),
            ] {
                let source = format!("{property}:{components}");
                let [top, right, bottom, left] = expected.map(SpacingLength::Rem);
                let parsed = if property == "margin" {
                    [
                        Property::MarginTop(top),
                        Property::MarginRight(right),
                        Property::MarginBottom(bottom),
                        Property::MarginLeft(left),
                    ]
                } else {
                    [
                        Property::PaddingTop(top),
                        Property::PaddingRight(right),
                        Property::PaddingBottom(bottom),
                        Property::PaddingLeft(left),
                    ]
                };
                assert_eq!(parse_declarations(&source), parsed, "{source}");
            }
        }
        assert_eq!(
            parse_declarations(
                "padding:1rem 2rem 3rem 4rem;padding:-1rem;padding:1e100rem;padding:calc(1rem + 2px)"
            ),
            [
                Property::PaddingTop(SpacingLength::Rem(1.0)),
                Property::PaddingRight(SpacingLength::Rem(2.0)),
                Property::PaddingBottom(SpacingLength::Rem(3.0)),
                Property::PaddingLeft(SpacingLength::Rem(4.0)),
            ]
        );
    }

    #[test]
    fn parses_em_spacing_longhands_and_box_shorthand_expansions() {
        assert_eq!(
            parse_declarations(
                "margin-top:-1EM;margin-right:2em;margin-bottom:3Em;margin-left:4em;padding-top:1em;padding-right:2em;padding-bottom:3em;padding-left:4em"
            ),
            [
                Property::MarginTop(SpacingLength::Em(-1.0)),
                Property::MarginRight(SpacingLength::Em(2.0)),
                Property::MarginBottom(SpacingLength::Em(3.0)),
                Property::MarginLeft(SpacingLength::Em(4.0)),
                Property::PaddingTop(SpacingLength::Em(1.0)),
                Property::PaddingRight(SpacingLength::Em(2.0)),
                Property::PaddingBottom(SpacingLength::Em(3.0)),
                Property::PaddingLeft(SpacingLength::Em(4.0)),
            ]
        );
        for property in ["margin", "padding"] {
            for (components, expected) in [
                ("1em", [1.0, 1.0, 1.0, 1.0]),
                ("1em 2em", [1.0, 2.0, 1.0, 2.0]),
                ("1em 2em 3em", [1.0, 2.0, 3.0, 2.0]),
                ("1em 2em 3em 4em", [1.0, 2.0, 3.0, 4.0]),
            ] {
                let [top, right, bottom, left] = expected.map(SpacingLength::Em);
                let expected = if property == "margin" {
                    [
                        Property::MarginTop(top),
                        Property::MarginRight(right),
                        Property::MarginBottom(bottom),
                        Property::MarginLeft(left),
                    ]
                } else {
                    [
                        Property::PaddingTop(top),
                        Property::PaddingRight(right),
                        Property::PaddingBottom(bottom),
                        Property::PaddingLeft(left),
                    ]
                };
                let source = format!("{property}:{components}");
                assert_eq!(parse_declarations(&source), expected, "{source}");
            }
        }
        assert_eq!(
            parse_declarations(
                "padding:1em 2em 3em 4em;padding:-1em;padding:1e100em;padding:calc(1em + 2px)"
            ),
            [
                Property::PaddingTop(SpacingLength::Em(1.0)),
                Property::PaddingRight(SpacingLength::Em(2.0)),
                Property::PaddingBottom(SpacingLength::Em(3.0)),
                Property::PaddingLeft(SpacingLength::Em(4.0)),
            ]
        );
    }

    #[test]
    fn parses_non_negative_min_max_constraints_and_unbounded_maxima() {
        assert_eq!(
            parse_declarations(
                "min-width: 10px; max-width: none; min-height: 0; max-height: 20px; min-width: -1px; max-height: -2px;"
            ),
            [
                Property::MinWidth(LengthPercentage::Length(10.0)),
                Property::MaxWidth(None),
                Property::MinHeight(0.0),
                Property::MaxHeight(Some(20.0)),
            ]
        );
    }

    #[test]
    fn parses_supported_line_height_values_and_rejects_negative_or_invalid_values() {
        assert_eq!(
            parse_declarations(
                "line-height: normal; line-height: 1.5; line-height: 24px; line-height: 120%; line-height: 1.25em; line-height: -1; line-height: -2px; line-height: -10%; line-height: -1em; line-height: NaN; line-height: inf; line-height: 2rem;"
            ),
            [
                Property::LineHeight(LineHeightValue::Normal),
                Property::LineHeight(LineHeightValue::Number(1.5)),
                Property::LineHeight(LineHeightValue::Length(24.0)),
                Property::LineHeight(LineHeightValue::Percentage(120.0)),
                Property::LineHeight(LineHeightValue::Em(1.25)),
                Property::LineHeight(LineHeightValue::Rem(2.0)),
            ]
        );
    }

    #[test]
    fn parses_root_relative_line_height_values() {
        assert_eq!(
            parse_declarations("line-height: 1.25REM; line-height: -1rem; line-height: 2reem;"),
            [Property::LineHeight(LineHeightValue::Rem(1.25))]
        );
    }

    #[test]
    fn parses_relative_line_height_calculations_with_bounded_sum_grammar() {
        assert_eq!(
            parse_declarations(
                "line-height: calc(1em + 2px); line-height: calc(50% - 1rem); line-height: calc(-1rem + 3em); line-height: calc(1em+2px); line-height: calc(1em * 2); line-height: calc((1em + 2px));"
            ),
            [
                Property::LineHeight(LineHeightValue::Calculation(LineHeightCalculation {
                    absolute_px: 2.0,
                    element_font_scale: 1.0,
                    root_font_scale: 0.0,
                })),
                Property::LineHeight(LineHeightValue::Calculation(LineHeightCalculation {
                    absolute_px: 0.0,
                    element_font_scale: 0.5,
                    root_font_scale: -1.0,
                })),
                Property::LineHeight(LineHeightValue::Calculation(LineHeightCalculation {
                    absolute_px: 0.0,
                    element_font_scale: 3.0,
                    root_font_scale: -1.0,
                })),
            ]
        );

        let twenty_terms = vec!["1em"; 20].join(" + ");
        let twenty_one_terms = vec!["1em"; 21].join(" + ");
        assert_eq!(
            parse_declarations(&format!("line-height: calc({twenty_terms})")).len(),
            1
        );
        assert!(parse_declarations(&format!("line-height: calc({twenty_one_terms})")).is_empty());
    }

    #[test]
    fn parses_line_height_css_wide_values_as_exact_case_insensitive_keywords() {
        assert_eq!(
            parse_declarations(
                "line-height: INITIAL; line-height: InHeRiT; line-height: UNSET; line-height: normal"
            ),
            [
                Property::LineHeight(LineHeightValue::Normal),
                Property::LineHeightInherit,
                Property::LineHeightInherit,
                Property::LineHeight(LineHeightValue::Normal),
            ]
        );
        assert!(parse_declarations(
            "line-height: initial 1.5; line-height: inherit 20px; line-height: unset normal; line-height: revert; line-height: revert-layer"
        )
        .is_empty());
    }

    #[test]
    fn parses_display_css_wide_values_as_exact_case_insensitive_keywords() {
        assert_eq!(
            parse_declarations(
                "display: INITIAL; display: UNSET; display: InHeRiT; display: inline; display: FLEX"
            ),
            [
                Property::Display(crate::Display::Inline),
                Property::Display(crate::Display::Inline),
                Property::DisplayInherit,
                Property::Display(crate::Display::Inline),
                Property::Display(crate::Display::Flex),
            ]
        );
        assert!(parse_declarations(
            "display: initial block; display: inherit inline; display: unset flex; display: revert; display: revert-layer"
        )
        .is_empty());
    }

    #[test]
    fn parses_flex_direction_css_wide_values_as_exact_case_insensitive_keywords() {
        assert_eq!(
            parse_declarations(
                "flex-direction: INITIAL; flex-direction: UNSET; flex-direction: InHeRiT; flex-direction: row-reverse; flex-direction: column"
            ),
            [
                Property::FlexDirection(FlexDirection::Row),
                Property::FlexDirection(FlexDirection::Row),
                Property::FlexDirectionInherit,
                Property::FlexDirection(FlexDirection::RowReverse),
                Property::FlexDirection(FlexDirection::Column),
            ]
        );
        assert!(parse_declarations(
            "flex-direction: initial row; flex-direction: inherit row; flex-direction: unset column; flex-direction: revert; flex-direction: revert-layer"
        )
        .is_empty());
    }

    #[test]
    fn parses_justify_content_alignment_and_css_wide_values() {
        assert_eq!(
            parse_declarations(
                "justify-content: INITIAL; justify-content: UNSET; justify-content: InHeRiT; justify-content: \tNORMAL\u{000c}; justify-content: flex-start; justify-content: start; justify-content: \tSaFe  center\u{000c}; justify-content: UNSAFE end; justify-content: safe flex-start; justify-content: unsafe FLEX-END; justify-content: LEFT; justify-content: Right; justify-content: SAFE left; justify-content: UNSAFE RIGHT"
            ),
            [
                Property::JustifyContent(JustifyContent::Normal),
                Property::JustifyContent(JustifyContent::Normal),
                Property::JustifyContentInherit,
                Property::JustifyContent(JustifyContent::Normal),
                Property::JustifyContent(JustifyContent::FlexStart),
                Property::JustifyContent(JustifyContent::Start),
                Property::JustifyContent(JustifyContent::SafeCenter),
                Property::JustifyContent(JustifyContent::UnsafeEnd),
                Property::JustifyContent(JustifyContent::SafeFlexStart),
                Property::JustifyContent(JustifyContent::UnsafeFlexEnd),
                Property::JustifyContent(JustifyContent::Left),
                Property::JustifyContent(JustifyContent::Right),
                Property::JustifyContent(JustifyContent::SafeLeft),
                Property::JustifyContent(JustifyContent::UnsafeRight),
            ]
        );
        assert!(parse_declarations(
            "justify-content: initial start; justify-content: inherit flex-start; justify-content: unset center; justify-content: safe; justify-content: unsafe; justify-content: safe space-between; justify-content: safe left right; justify-content: left center; justify-content: safe center end; justify-content: revert; justify-content: revert-layer"
        )
        .is_empty());
    }

    #[test]
    fn parses_bounded_text_alignment_values_and_ignores_unsupported_values() {
        assert_eq!(
            parse_declarations(
                "text-align: center; text-align: right; text-align: START; text-align: end; text-align: justify; text-align: JUSTIFY-ALL; text-align: match-parent;"
            ),
            [
                Property::TextAlign(TextAlign::Center),
                Property::TextAlign(TextAlign::Right),
                Property::TextAlign(TextAlign::Start),
                Property::TextAlign(TextAlign::End),
                Property::TextAlign(TextAlign::Justify),
                Property::TextAlignJustifyAll,
            ]
        );
    }

    #[test]
    fn parses_bounded_text_align_last_values_and_ignores_unsupported_values() {
        assert_eq!(
            parse_declarations(
                "text-align-last: auto; text-align-last: center; text-align-last: RIGHT; text-align-last: start; text-align-last: end; text-align-last: left; text-align-last: JUSTIFY; text-align-last: match-parent;"
            ),
            [
                Property::TextAlignLast(TextAlignLast::Auto),
                Property::TextAlignLast(TextAlignLast::Center),
                Property::TextAlignLast(TextAlignLast::Right),
                Property::TextAlignLast(TextAlignLast::Start),
                Property::TextAlignLast(TextAlignLast::End),
                Property::TextAlignLast(TextAlignLast::Left),
                Property::TextAlignLast(TextAlignLast::Justify),
            ]
        );
    }

    #[test]
    fn parses_bounded_text_justify_values_and_supported_css_wide_keywords() {
        assert_eq!(
            parse_declarations(
                "text-justify: auto; text-justify: NONE; text-justify: INTER-WORD; text-justify: initial; text-justify: inherit; text-justify: unset; text-justify: inter-character; text-justify: distribute;"
            ),
            [
                Property::TextJustify(TextJustify::Auto),
                Property::TextJustify(TextJustify::None),
                Property::TextJustify(TextJustify::InterWord),
                Property::TextJustify(TextJustify::Auto),
                Property::TextJustifyInherit,
                Property::TextJustifyInherit,
                Property::TextJustify(TextJustify::InterCharacter),
                Property::TextJustify(TextJustify::InterCharacter),
            ]
        );
    }

    #[test]
    fn parses_signed_text_indent_lengths_and_percentages() {
        assert_eq!(
            parse_declarations(
                "text-indent: 12px; text-indent: -4px; text-indent: 25%; text-indent: -10%; text-indent: 0; text-indent: each-line 2em; text-indent: -3rem EACH-LINE; text-indent: EACH-LINE -25%; text-indent: hanging 1em; text-indent: 1em hanging; text-indent: each-line 1em each-line; text-indent: NaNpx;"
            ),
            [
                Property::TextIndent(TextIndentValue {
                    value: TextIndentLength::Length(12.0),
                    each_line: false,
                    hanging: false,
                }),
                Property::TextIndent(TextIndentValue {
                    value: TextIndentLength::Length(-4.0),
                    each_line: false,
                    hanging: false,
                }),
                Property::TextIndent(TextIndentValue {
                    value: TextIndentLength::Percentage(25.0),
                    each_line: false,
                    hanging: false,
                }),
                Property::TextIndent(TextIndentValue {
                    value: TextIndentLength::Percentage(-10.0),
                    each_line: false,
                    hanging: false,
                }),
                Property::TextIndent(TextIndentValue {
                    value: TextIndentLength::Length(0.0),
                    each_line: false,
                    hanging: false,
                }),
                Property::TextIndent(TextIndentValue {
                    value: TextIndentLength::Em(2.0),
                    each_line: true,
                    hanging: false,
                }),
                Property::TextIndent(TextIndentValue {
                    value: TextIndentLength::Rem(-3.0),
                    each_line: true,
                    hanging: false,
                }),
                Property::TextIndent(TextIndentValue {
                    value: TextIndentLength::Percentage(-25.0),
                    each_line: true,
                    hanging: false,
                }),
                Property::TextIndent(TextIndentValue {
                    value: TextIndentLength::Em(1.0),
                    each_line: false,
                    hanging: true,
                }),
                Property::TextIndent(TextIndentValue {
                    value: TextIndentLength::Em(1.0),
                    each_line: false,
                    hanging: true,
                }),
            ]
        );
    }

    #[test]
    fn parses_text_indent_modifiers_in_any_order_and_composes_them() {
        let declarations = parse_declarations(
            "text-indent:hanging each-line 1em;text-indent:1em hanging each-line;text-indent:each-line 1em hanging;",
        );
        assert_eq!(declarations.len(), 3);
        assert!(declarations.iter().all(|declaration| matches!(
            declaration,
            Property::TextIndent(TextIndentValue {
                value: TextIndentLength::Em(1.0),
                each_line: true,
                hanging: true,
            })
        )));

        let calculation = parse_declarations("text-indent:calc(1em + 2px) hanging each-line;");
        assert!(matches!(
            calculation.as_slice(),
            [Property::TextIndent(TextIndentValue {
                value: TextIndentLength::Calculation(_),
                each_line: true,
                hanging: true,
            })]
        ));

        let percentage_calculation =
            parse_declarations("text-indent:calc(10% + 1em - 2px) hanging;text-indent:calc(25%);");
        assert_eq!(percentage_calculation.len(), 2);
        assert!(percentage_calculation.iter().all(|declaration| matches!(
            declaration,
            Property::TextIndent(TextIndentValue {
                value: TextIndentLength::Calculation(_),
                ..
            })
        )));
    }

    #[test]
    fn parses_font_relative_text_indent_lengths_with_bounded_calculations() {
        assert_eq!(
            parse_declarations(
                "text-indent:1EM;text-indent:-1REM;text-indent:calc(1em);text-indent:calc(1rem - 4em + 12px);text-indent:each-line calc(1em + 2px);"
            )
            .len(),
            5
        );

        for invalid in [
            "text-indent:calc(calc(1em + 2px));",
            "text-indent:calc(1em * 2);",
            "text-indent:calc(1em / 2);",
            "text-indent:calc(1em +2px);",
            "text-indent:calc(1em+ 2px);",
            "text-indent:calc(1%+ 2em);",
            "text-indent:calc(1em + 2px) hanging hanging;",
            "text-indent:1em 2em;",
        ] {
            assert!(parse_declarations(invalid).is_empty(), "{invalid}");
        }

        let maximum_terms = format!("text-indent:calc({});", ["1em"; 20].join(" + "));
        assert_eq!(parse_declarations(&maximum_terms).len(), 1);
        let too_many_terms = format!("text-indent:calc({});", ["1em"; 21].join(" + "));
        assert!(parse_declarations(&too_many_terms).is_empty());
        let maximum_percentage_terms = format!("text-indent:calc({});", ["1%"; 20].join(" + "));
        assert_eq!(parse_declarations(&maximum_percentage_terms).len(), 1);
        let too_many_percentage_terms = format!("text-indent:calc({});", ["1%"; 21].join(" + "));
        assert!(parse_declarations(&too_many_percentage_terms).is_empty());
    }

    #[test]
    fn parses_bounded_word_spacing_lengths_and_normal() {
        assert_eq!(
            parse_declarations(
                "word-spacing: normal; word-spacing: 4px; word-spacing: -2px; word-spacing: 0; word-spacing: +0; word-spacing: 1em; word-spacing: 5%; word-spacing: calc(2px + 2px); word-spacing: NaNpx; word-spacing: 4097px; word-spacing: -4097px; word-spacing: 4096px; word-spacing: -4096px;"
            ),
            [
                Property::WordSpacing(WordSpacingValue::Normal),
                Property::WordSpacing(WordSpacingValue::Length(SpacingLength::Absolute(4.0))),
                Property::WordSpacing(WordSpacingValue::Length(SpacingLength::Absolute(-2.0))),
                Property::WordSpacing(WordSpacingValue::Length(SpacingLength::Absolute(0.0))),
                Property::WordSpacing(WordSpacingValue::Length(SpacingLength::Absolute(0.0))),
                Property::WordSpacing(WordSpacingValue::Length(SpacingLength::Em(1.0))),
                Property::WordSpacing(WordSpacingValue::Length(SpacingLength::Absolute(4.0))),
                Property::WordSpacing(WordSpacingValue::Length(SpacingLength::Absolute(4096.0))),
                Property::WordSpacing(WordSpacingValue::Length(SpacingLength::Absolute(-4096.0))),
            ]
        );
    }

    #[test]
    fn parses_font_relative_word_spacing_lengths_and_bounded_calculations() {
        for value in ["2EM", "-1rem", "calc(1px + 2EM - .5rem)", "calc(0em + 0px)"] {
            assert_eq!(
                parse_declarations(&format!("word-spacing: {value};")).len(),
                1,
                "expected supported word-spacing value: {value}"
            );
        }

        for value in [
            "10%",
            "calc(1em+1px)",
            "calc(1em * 2)",
            "calc(calc(1em + 1px))",
        ] {
            assert!(
                parse_declarations(&format!("word-spacing: {value};")).is_empty(),
                "expected unsupported word-spacing value to be ignored: {value}"
            );
        }

        let twenty_terms = ["1em"; 20].join(" + ");
        let twenty_one_terms = ["1em"; 21].join(" + ");
        assert_eq!(
            parse_declarations(&format!("word-spacing: calc({twenty_terms});")).len(),
            1
        );
        assert!(parse_declarations(&format!("word-spacing: calc({twenty_one_terms});")).is_empty());
    }

    #[test]
    fn parses_bounded_letter_spacing_lengths_and_normal() {
        assert_eq!(
            parse_declarations(
                "letter-spacing: normal; letter-spacing: 4px; letter-spacing: -2px; letter-spacing: 0; letter-spacing: +0; letter-spacing: 1em; letter-spacing: 5%; letter-spacing: calc(2px + 2px); letter-spacing: NaNpx; letter-spacing: 4097px; letter-spacing: -4097px; letter-spacing: 4096px; letter-spacing: -4096px;"
            ),
            [
                Property::LetterSpacing(LetterSpacingValue::Normal),
                Property::LetterSpacing(LetterSpacingValue::Length(SpacingLength::Absolute(4.0))),
                Property::LetterSpacing(LetterSpacingValue::Length(SpacingLength::Absolute(-2.0))),
                Property::LetterSpacing(LetterSpacingValue::Length(SpacingLength::Absolute(0.0))),
                Property::LetterSpacing(LetterSpacingValue::Length(SpacingLength::Absolute(0.0))),
                Property::LetterSpacing(LetterSpacingValue::Length(SpacingLength::Em(1.0))),
                Property::LetterSpacing(LetterSpacingValue::Length(SpacingLength::Absolute(4.0))),
                Property::LetterSpacing(LetterSpacingValue::Length(SpacingLength::Absolute(
                    4096.0
                ))),
                Property::LetterSpacing(LetterSpacingValue::Length(SpacingLength::Absolute(
                    -4096.0
                ))),
            ]
        );

        for value in ["1EM", "-.5REM", "calc(.5em + .25REM - 2px)"] {
            assert_eq!(
                parse_declarations(&format!("letter-spacing: {value};")).len(),
                1,
                "expected supported relative letter-spacing value: {value}"
            );
        }

        for value in [
            "5%",
            "calc(1em+1px)",
            "calc(1em * 2)",
            "calc(calc(1em + 1px))",
            "calc(1em + 1vw)",
        ] {
            assert!(
                parse_declarations(&format!("letter-spacing: {value};")).is_empty(),
                "expected unsupported letter-spacing value to be ignored: {value}"
            );
        }

        let twenty_terms = ["1em"; 20].join(" + ");
        let twenty_one_terms = ["1em"; 21].join(" + ");
        assert_eq!(
            parse_declarations(&format!("letter-spacing: calc({twenty_terms});")).len(),
            1
        );
        assert!(
            parse_declarations(&format!("letter-spacing: calc({twenty_one_terms});")).is_empty()
        );
    }

    #[test]
    fn parses_bounded_text_decoration_values() {
        assert_eq!(
            parse_declarations(
                "text-decoration: underline; text-decoration-line: NONE; text-decoration-line: blink; text-decoration: underline solid; text-decoration-style: DOUBLE; text-decoration: double underline; text-decoration: double; text-decoration: underline dotted; text-decoration: underline underline; text-decoration-style: dotted; text-decoration-line: LINE-THROUGH; text-decoration: line-through double; text-decoration-line: underline line-through; text-decoration-line: overline underline line-through; text-decoration: underline overline double; text-decoration: none underline; text-decoration: underline overline underline; text-decoration: blink underline; text-decoration-line: none underline; text-decoration-line: underline overline underline; text-decoration-line: OVERLINE; text-decoration: overline double;"
            ),
            [
                Property::TextDecorationLine(TextDecorationLine::Underline),
                Property::TextDecorationColor(None),
                Property::TextDecorationStyle(TextDecorationStyle::Solid),
                Property::TextDecorationLine(TextDecorationLine::None),
                Property::TextDecorationLine(TextDecorationLine::Underline),
                Property::TextDecorationColor(None),
                Property::TextDecorationStyle(TextDecorationStyle::Solid),
                Property::TextDecorationStyle(TextDecorationStyle::Double),
                Property::TextDecorationLine(TextDecorationLine::Underline),
                Property::TextDecorationColor(None),
                Property::TextDecorationStyle(TextDecorationStyle::Double),
                Property::TextDecorationLine(TextDecorationLine::None),
                Property::TextDecorationColor(None),
                Property::TextDecorationStyle(TextDecorationStyle::Double),
                Property::TextDecorationLine(TextDecorationLine::LineThrough),
                Property::TextDecorationLine(TextDecorationLine::LineThrough),
                Property::TextDecorationColor(None),
                Property::TextDecorationStyle(TextDecorationStyle::Double),
                Property::TextDecorationLine(TextDecorationLine::UnderlineLineThrough),
                Property::TextDecorationLine(TextDecorationLine::UnderlineOverlineLineThrough),
                Property::TextDecorationLine(TextDecorationLine::UnderlineOverline),
                Property::TextDecorationColor(None),
                Property::TextDecorationStyle(TextDecorationStyle::Double),
                Property::TextDecorationLine(TextDecorationLine::Overline),
                Property::TextDecorationLine(TextDecorationLine::Overline),
                Property::TextDecorationColor(None),
                Property::TextDecorationStyle(TextDecorationStyle::Double),
            ]
        );
    }

    #[test]
    fn parses_text_decoration_color_and_currentcolor() {
        assert_eq!(
            parse_declarations(
                "text-decoration-color: #1234; text-decoration-color: CURRENTCOLOR; text-decoration-color:invalid; text-decoration-color:red blue;"
            ),
            [
                Property::TextDecorationColor(Some(Color::rgba(0x11, 0x22, 0x33, 0x44))),
                Property::TextDecorationColor(None),
            ]
        );
    }

    #[test]
    fn parses_text_decoration_shorthand_colors_and_rejects_duplicates() {
        assert_eq!(
            parse_declarations(
                "text-decoration: red; text-decoration: red underline double; text-decoration: double blue overline; text-decoration: rgb(255, 0, 0) underline overline line-through double; text-decoration: underline double currentColor; text-decoration: underline red blue; text-decoration: underline double solid; text-decoration: dotted red underline; text-decoration: none red;"
            ),
            [
                Property::TextDecorationLine(TextDecorationLine::None),
                Property::TextDecorationColor(Some(Color::rgb(255, 0, 0))),
                Property::TextDecorationStyle(TextDecorationStyle::Solid),
                Property::TextDecorationLine(TextDecorationLine::Underline),
                Property::TextDecorationColor(Some(Color::rgb(255, 0, 0))),
                Property::TextDecorationStyle(TextDecorationStyle::Double),
                Property::TextDecorationLine(TextDecorationLine::Overline),
                Property::TextDecorationColor(Some(Color::rgb(0, 0, 255))),
                Property::TextDecorationStyle(TextDecorationStyle::Double),
                Property::TextDecorationLine(TextDecorationLine::UnderlineOverlineLineThrough),
                Property::TextDecorationColor(Some(Color::rgb(255, 0, 0))),
                Property::TextDecorationStyle(TextDecorationStyle::Double),
                Property::TextDecorationLine(TextDecorationLine::Underline),
                Property::TextDecorationColor(None),
                Property::TextDecorationStyle(TextDecorationStyle::Double),
                Property::TextDecorationLine(TextDecorationLine::None),
                Property::TextDecorationColor(Some(Color::rgb(255, 0, 0))),
                Property::TextDecorationStyle(TextDecorationStyle::Solid),
            ]
        );
    }

    #[test]
    fn parses_supported_white_space_values() {
        assert_eq!(
            parse_declarations(
                "white-space: PRE-LINE; white-space: NOWRAP; white-space: pre; white-space: normal; white-space: PRE-WRAP; white-space: BREAK-SPACES;"
            ),
            [
                Property::WhiteSpace(WhiteSpace::PreLine),
                Property::WhiteSpace(WhiteSpace::NoWrap),
                Property::WhiteSpace(WhiteSpace::Pre),
                Property::WhiteSpace(WhiteSpace::Normal),
                Property::WhiteSpace(WhiteSpace::PreWrap),
                Property::WhiteSpace(WhiteSpace::BreakSpaces),
            ]
        );
    }

    #[test]
    fn parses_bounded_text_transform_values_and_ignores_unsupported_values() {
        assert_eq!(
            parse_declarations(
                "text-transform:none;text-transform:lowercase;text-transform:uppercase;text-transform:UPPERCASE;text-transform:full-width;text-transform:FULL-WIDTH;text-transform:full-size-kana;text-transform:FULL-SIZE-KANA;text-transform:full-width full-size-kana;text-transform:FULL-SIZE-KANA FULL-WIDTH;text-transform:uppercase full-width;text-transform:full-width uppercase;text-transform:full-size-kana uppercase;text-transform:lowercase full-width;text-transform:full-width lowercase;text-transform:full-width\u{000b}full-size-kana;text-transform:initial;text-transform:inherit;text-transform:unset;text-transform:revert"
            ),
            [
                Property::TextTransform(TextTransform::None),
                Property::TextTransform(TextTransform::Lowercase),
                Property::TextTransform(TextTransform::Uppercase),
                Property::TextTransform(TextTransform::Uppercase),
                Property::TextTransform(TextTransform::FullWidth),
                Property::TextTransform(TextTransform::FullWidth),
                Property::TextTransform(TextTransform::FullSizeKana),
                Property::TextTransform(TextTransform::FullSizeKana),
                Property::TextTransform(TextTransform::FullWidthFullSizeKana),
                Property::TextTransform(TextTransform::FullWidthFullSizeKana),
                Property::TextTransformComponents(TextTransformComponents::new(
                    TextTransformCase::Uppercase,
                    true,
                    false,
                )),
                Property::TextTransformComponents(TextTransformComponents::new(
                    TextTransformCase::Uppercase,
                    true,
                    false,
                )),
                Property::TextTransformComponents(TextTransformComponents::new(
                    TextTransformCase::Uppercase,
                    false,
                    true,
                )),
                Property::TextTransformComponents(TextTransformComponents::new(
                    TextTransformCase::Lowercase,
                    true,
                    false,
                )),
                Property::TextTransformComponents(TextTransformComponents::new(
                    TextTransformCase::Lowercase,
                    true,
                    false,
                )),
                Property::TextTransform(TextTransform::None),
                Property::TextTransformInherit,
                Property::TextTransformInherit,
            ]
        );
    }

    #[test]
    fn parses_capitalize_compositions_and_rejects_conflicting_case_operations() {
        let declarations = parse_declarations(
            "text-transform:capitalize;text-transform:capitalize full-width;text-transform:full-size-kana capitalize;text-transform:capitalize full-width full-size-kana;text-transform:capitalize capitalize;text-transform:capitalize lowercase;text-transform:uppercase capitalize;text-transform:lowercase uppercase",
        );

        assert_eq!(
            declarations,
            [
                Property::TextTransformComponents(TextTransformComponents::new_with_capitalize(
                    TextTransformCase::None,
                    true,
                    false,
                    false,
                )),
                Property::TextTransformComponents(TextTransformComponents::new_with_capitalize(
                    TextTransformCase::None,
                    true,
                    true,
                    false,
                )),
                Property::TextTransformComponents(TextTransformComponents::new_with_capitalize(
                    TextTransformCase::None,
                    true,
                    false,
                    true,
                )),
                Property::TextTransformComponents(TextTransformComponents::new_with_capitalize(
                    TextTransformCase::None,
                    true,
                    true,
                    true,
                )),
            ]
        );
    }

    #[test]
    fn parses_uppercase_full_width_in_either_keyword_order() {
        let declarations = parse_declarations(
            "text-transform:uppercase full-width;text-transform:full-width uppercase",
        );

        assert_eq!(declarations.len(), 2);
        assert_eq!(declarations[0], declarations[1]);
    }

    #[test]
    fn parses_lowercase_full_width_in_either_keyword_order() {
        let declarations = parse_declarations(
            "text-transform:lowercase full-width;text-transform:full-width lowercase",
        );

        assert_eq!(declarations.len(), 2);
        assert_eq!(declarations[0], declarations[1]);
    }

    #[test]
    fn parses_lowercase_full_size_kana_in_either_keyword_order() {
        let declarations = parse_declarations(
            "text-transform:lowercase full-size-kana;text-transform:full-size-kana lowercase",
        );

        assert_eq!(declarations.len(), 2);
        assert_eq!(declarations[0], declarations[1]);
    }

    #[test]
    fn parses_case_width_and_kana_compositions_in_any_keyword_order() {
        let declarations = parse_declarations(
            "text-transform:lowercase full-size-kana;text-transform:full-size-kana lowercase;text-transform:uppercase full-size-kana;text-transform:full-size-kana uppercase;text-transform:lowercase full-width full-size-kana;text-transform:lowercase full-size-kana full-width;text-transform:full-width lowercase full-size-kana;text-transform:full-width full-size-kana lowercase;text-transform:full-size-kana lowercase full-width;text-transform:full-size-kana full-width lowercase;text-transform:uppercase full-width full-size-kana;text-transform:uppercase full-size-kana full-width;text-transform:full-width uppercase full-size-kana;text-transform:full-width full-size-kana uppercase;text-transform:full-size-kana uppercase full-width;text-transform:full-size-kana full-width uppercase",
        );

        assert_eq!(declarations.len(), 16);
        assert_eq!(declarations[0], declarations[1]);
        assert_eq!(declarations[2], declarations[3]);
        assert_eq!(
            declarations[0],
            Property::TextTransformComponents(TextTransformComponents::new(
                TextTransformCase::Lowercase,
                false,
                true,
            ))
        );
        assert_eq!(
            declarations[2],
            Property::TextTransformComponents(TextTransformComponents::new(
                TextTransformCase::Uppercase,
                false,
                true,
            ))
        );
        let lowercase_width_kana = Property::TextTransformComponents(TextTransformComponents::new(
            TextTransformCase::Lowercase,
            true,
            true,
        ));
        let uppercase_width_kana = Property::TextTransformComponents(TextTransformComponents::new(
            TextTransformCase::Uppercase,
            true,
            true,
        ));
        assert!(
            declarations[4..10]
                .iter()
                .all(|declaration| declaration == &lowercase_width_kana)
        );
        assert!(
            declarations[10..16]
                .iter()
                .all(|declaration| declaration == &uppercase_width_kana)
        );
    }

    #[test]
    fn rejects_duplicate_and_mutually_exclusive_text_transform_keywords() {
        assert!(parse_declarations(
            "text-transform:lowercase uppercase;text-transform:full-width full-width;text-transform:full-size-kana full-size-kana;text-transform:none full-width;text-transform:capitalize lowercase;text-transform:lowercase capitalize"
        )
        .is_empty());
    }

    #[test]
    fn recognizes_lowercase_text_transform() {
        assert_eq!(parse_declarations("text-transform:lowercase").len(), 1);
    }

    #[test]
    fn parses_non_negative_tab_size_numbers_and_pixel_lengths() {
        assert_eq!(
            parse_declarations(
                "tab-size: 4; tab-size: 0.5; tab-size: 2px; tab-size: 0; tab-size: 0px; tab-size: -1; tab-size: 2em; tab-size: 2%; tab-size: NaN; tab-size: Infinity;"
            ),
            [
                Property::TabSize(TabSizeValue::Number(4.0)),
                Property::TabSize(TabSizeValue::Number(0.5)),
                Property::TabSize(TabSizeValue::Length(2.0)),
                Property::TabSize(TabSizeValue::Number(0.0)),
                Property::TabSize(TabSizeValue::Length(0.0)),
                Property::TabSize(TabSizeValue::Em(2.0)),
            ]
        );
    }

    #[test]
    fn parses_font_relative_tab_size_lengths_and_bounded_calculations() {
        for value in ["2EM", "1rem", "calc(1px + 2EM - .5rem)", "calc(0em + 0px)"] {
            assert_eq!(
                parse_declarations(&format!("tab-size: {value};")).len(),
                1,
                "expected supported tab-size value: {value}"
            );
        }

        for value in [
            "-1em",
            "10%",
            "calc(1em+1px)",
            "calc(1em * 2)",
            "calc(calc(1em + 1px))",
        ] {
            assert!(
                parse_declarations(&format!("tab-size: {value};")).is_empty(),
                "expected unsupported tab-size value to be ignored: {value}"
            );
        }

        let twenty_terms = std::iter::repeat_n("1em", 20)
            .collect::<Vec<_>>()
            .join(" + ");
        let twenty_one_terms = std::iter::repeat_n("1em", 21)
            .collect::<Vec<_>>()
            .join(" + ");
        assert_eq!(
            parse_declarations(&format!("tab-size: calc({twenty_terms});")).len(),
            1
        );
        assert!(parse_declarations(&format!("tab-size: calc({twenty_one_terms});")).is_empty());
    }

    #[test]
    fn parses_bounded_overflow_wrap_values() {
        assert_eq!(
            parse_declarations(
                "overflow-wrap: ANYWHERE; overflow-wrap: normal; overflow-wrap: break-word; word-wrap: anywhere; word-wrap: BREAK-WORD; word-wrap: unsupported;"
            ),
            [
                Property::OverflowWrap(OverflowWrap::Anywhere),
                Property::OverflowWrap(OverflowWrap::Normal),
                Property::OverflowWrap(OverflowWrap::BreakWord),
                Property::OverflowWrap(OverflowWrap::Anywhere),
                Property::OverflowWrap(OverflowWrap::BreakWord),
            ]
        );
    }

    #[test]
    fn parses_bounded_word_break_values() {
        assert_eq!(
            parse_declarations("word-break: BREAK-ALL; word-break: normal; word-break: keep-all;"),
            [
                Property::WordBreak(WordBreak::BreakAll),
                Property::WordBreak(WordBreak::Normal),
                Property::WordBreak(WordBreak::KeepAll),
            ]
        );
    }

    #[test]
    fn parses_supported_line_break_values_and_inheritance_keywords() {
        assert_eq!(
            parse_declarations(
                "line-break: ANYWHERE; line-break: auto; line-break: initial; line-break: inherit; line-break: unset; line-break: loose; line-break: normal; line-break: strict; line-break: unsupported;"
            ),
            [
                Property::LineBreak(LineBreak::Anywhere),
                Property::LineBreak(LineBreak::Auto),
                Property::LineBreak(LineBreak::Auto),
                Property::LineBreakInherit,
                Property::LineBreakInherit,
                Property::LineBreak(LineBreak::Loose),
                Property::LineBreak(LineBreak::Normal),
                Property::LineBreak(LineBreak::Strict),
            ]
        );
    }

    #[test]
    fn parses_supported_hyphens_values_and_inheritance_keywords() {
        assert_eq!(
            parse_declarations(
                "hyphens: NONE; hyphens: manual; hyphens: initial; hyphens: inherit; hyphens: unset; hyphens: auto; hyphens: unsupported;"
            ),
            [
                Property::Hyphens(Hyphens::None),
                Property::Hyphens(Hyphens::Manual),
                Property::Hyphens(Hyphens::Manual),
                Property::HyphensInherit,
                Property::HyphensInherit,
            ]
        );
    }

    #[test]
    fn parses_relative_position_and_pixel_or_auto_offsets() {
        assert_eq!(
            parse_declarations(
                "position: relative; left: -2px; right: auto; top: 0; bottom: 3px; position: fixed;"
            ),
            [
                Property::Position(Position::Relative),
                Property::Left(Some(-2.0)),
                Property::Right(None),
                Property::Top(Some(0.0)),
                Property::Bottom(Some(3.0)),
                Property::Position(Position::Fixed),
            ]
        );
        assert_eq!(
            parse_declarations(
                "position: absolute; right: -6px; bottom: 10px; left: auto; top: 0;"
            ),
            [
                Property::Position(Position::Absolute),
                Property::Right(Some(-6.0)),
                Property::Bottom(Some(10.0)),
                Property::Left(None),
                Property::Top(Some(0.0)),
            ]
        );
    }

    #[test]
    fn parses_percentage_position_insets_on_physical_and_logical_sides() {
        assert_eq!(
            parse_declarations(
                "left: 10%; top: -5%; right: auto; bottom: 12.5%; inset: 10% 20% 30% 40%; inset-block: 1% 2%; inset-inline-start: 3%;"
            ),
            [
                Property::LeftPercentage(10.0),
                Property::TopPercentage(-5.0),
                Property::Right(None),
                Property::BottomPercentage(12.5),
                Property::TopPercentage(10.0),
                Property::RightPercentage(20.0),
                Property::BottomPercentage(30.0),
                Property::LeftPercentage(40.0),
                Property::TopPercentage(1.0),
                Property::BottomPercentage(2.0),
                Property::LeftPercentage(3.0),
            ]
        );
        assert!(
            parse_declarations("left: infinity%; top: calc(10% + 1px); inset: calc(10% + 1px);")
                .is_empty()
        );
    }

    #[test]
    fn parses_physical_inset_shorthand_and_rejects_invalid_values_atomically() {
        assert_eq!(
            parse_declarations(
                "inset: 1px; inset: 2px 3px; inset: 1px 2px 3px; inset: 1px 2px 3px 4px; inset: auto 4px auto 2px; inset: calc(1pc + 12px) auto 3px 4px;"
            ),
            [
                Property::Top(Some(1.0)),
                Property::Right(Some(1.0)),
                Property::Bottom(Some(1.0)),
                Property::Left(Some(1.0)),
                Property::Top(Some(2.0)),
                Property::Right(Some(3.0)),
                Property::Bottom(Some(2.0)),
                Property::Left(Some(3.0)),
                Property::Top(Some(1.0)),
                Property::Right(Some(2.0)),
                Property::Bottom(Some(3.0)),
                Property::Left(Some(2.0)),
                Property::Top(Some(1.0)),
                Property::Right(Some(2.0)),
                Property::Bottom(Some(3.0)),
                Property::Left(Some(4.0)),
                Property::Top(None),
                Property::Right(Some(4.0)),
                Property::Bottom(None),
                Property::Left(Some(2.0)),
                Property::Top(Some(28.0)),
                Property::Right(None),
                Property::Bottom(Some(3.0)),
                Property::Left(Some(4.0)),
            ]
        );
        assert!(parse_declarations(
            "inset:; inset: 1px 2px 3px 4px 5px; inset: 1em; inset: calc(1px + 2%); inset: calc(1px +);"
        )
        .is_empty());
    }

    #[test]
    fn parses_logical_inset_shorthands_and_rejects_invalid_values_atomically() {
        assert_eq!(
            parse_declarations(
                "inset-block: 1px; inset-block: 2px 3px; inset-inline: auto; inset-inline: calc(1pc + 12px) auto;"
            ),
            [
                Property::Top(Some(1.0)),
                Property::Bottom(Some(1.0)),
                Property::Top(Some(2.0)),
                Property::Bottom(Some(3.0)),
                Property::Left(None),
                Property::Right(None),
                Property::Left(Some(28.0)),
                Property::Right(None),
            ]
        );
        assert!(parse_declarations(
            "inset-block:; inset-block: 1px 2px 3px; inset-inline: 1em; inset-inline: calc(1px +);"
        )
        .is_empty());
    }

    #[test]
    fn parses_logical_inset_longhands_and_rejects_unsupported_values() {
        assert_eq!(
            parse_declarations(
                "inset-block-start: auto; inset-block-end: 1px; inset-inline-start: calc(1pc + 12px); inset-inline-end: -2px;"
            ),
            [
                Property::Top(None),
                Property::Bottom(Some(1.0)),
                Property::Left(Some(28.0)),
                Property::Right(Some(-2.0)),
            ]
        );
        assert!(parse_declarations(
            "inset-block-end: 1em; inset-inline-start: calc(1px +); inset-inline-end: calc(1px + 2em);"
        )
        .is_empty());
    }

    #[test]
    fn parses_compound_selectors_comment_and_declaration_shorthands() {
        let rules = parse_stylesheet(
            "/* retained as one parse pass */ p.note#title { margin: 1px 2px 3px; padding: 4px; color: #abc; width: 120px; }",
            0,
        );

        assert_eq!(rules.len(), 1);
        assert_eq!(
            rules[0].selectors[0].specificity(),
            super::Specificity(1, 1, 1)
        );
        assert_eq!(
            rules[0]
                .declarations
                .iter()
                .map(|declaration| declaration.property)
                .collect::<Vec<_>>(),
            [
                Property::MarginTop(SpacingLength::Absolute(1.0)),
                Property::MarginRight(SpacingLength::Absolute(2.0)),
                Property::MarginBottom(SpacingLength::Absolute(3.0)),
                Property::MarginLeft(SpacingLength::Absolute(2.0)),
                Property::PaddingTop(SpacingLength::Absolute(4.0)),
                Property::PaddingRight(SpacingLength::Absolute(4.0)),
                Property::PaddingBottom(SpacingLength::Absolute(4.0)),
                Property::PaddingLeft(SpacingLength::Absolute(4.0)),
                Property::Color(Color::rgb(170, 187, 204)),
                Property::Width(Some(LengthPercentage::Length(120.0))),
            ]
        );
    }

    #[test]
    fn placeholder_pseudo_element_is_terminal_and_adds_type_specificity() {
        let selector = parse_selector("form .field::PLACEHOLDER").unwrap();
        assert_eq!(selector.target(), super::SelectorTarget::Placeholder);
        assert_eq!(selector.specificity(), super::Specificity(0, 1, 2));

        let universal = parse_selector("::placeholder").unwrap();
        assert_eq!(universal.target(), super::SelectorTarget::Placeholder);
        assert_eq!(universal.specificity(), super::Specificity(0, 0, 1));

        for source in [
            "input ::placeholder",
            "input::placeholder span",
            "input::placeholder:hover",
            "input::placeholder::before",
            "input:placeholder",
            "input:not(::placeholder)",
        ] {
            assert!(parse_selector(source).is_none(), "accepted {source}");
        }

        let valid_list = parse_stylesheet(
            ".field::placeholder, #target::placeholder { color: red; }",
            0,
        );
        assert_eq!(valid_list.len(), 1);
        assert_eq!(valid_list[0].selectors.len(), 2);
        assert!(
            valid_list[0]
                .selectors
                .iter()
                .all(|selector| selector.target() == super::SelectorTarget::Placeholder)
        );
        assert!(
            parse_stylesheet("input::before, input::placeholder { color: red; }", 0).is_empty()
        );
    }

    #[test]
    fn parses_matching_flat_and_nested_media_groups_in_source_order() {
        let source = "#target { color: black; } @media screen and (min-width: 320px) { #target { color: red; } @media (orientation: landscape) { #target { color: blue; } } } #target { color: green; }";
        let rules =
            parse_stylesheet_for_viewport(source, 10, Some(MediaViewport::new(400.0, 300.0)));

        assert_eq!(rules.len(), 4);
        assert_eq!(
            rules
                .iter()
                .map(|rule| rule.source_order)
                .collect::<Vec<_>>(),
            [10, 11, 12, 13]
        );
        assert_eq!(
            rules
                .iter()
                .map(|rule| rule.declarations[0].property)
                .collect::<Vec<_>>(),
            [
                Property::Color(Color::BLACK),
                Property::Color(Color::rgb(255, 0, 0)),
                Property::Color(Color::rgb(0, 0, 255)),
                Property::Color(Color::rgb(0, 128, 0)),
            ]
        );

        let portrait =
            parse_stylesheet_for_viewport(source, 0, Some(MediaViewport::new(400.0, 500.0)));
        assert_eq!(portrait.len(), 3);
        assert_eq!(
            portrait.last().unwrap().declarations[0].property,
            Property::Color(Color::rgb(0, 128, 0))
        );
    }

    #[test]
    fn malformed_media_groups_recover_at_the_following_rule_and_nesting_is_bounded() {
        let empty_condition = parse_stylesheet_for_viewport(
            "@media { #target { color: red; } } #target { color: blue; }",
            0,
            Some(MediaViewport::new(400.0, 300.0)),
        );
        assert_eq!(empty_condition.len(), 1);
        assert_eq!(
            empty_condition[0].declarations[0].property,
            Property::Color(Color::rgb(0, 0, 255))
        );

        let recovered = parse_stylesheet_for_viewport(
            "@media screen and (min-width: 320px { #target { color: red; } } #target { color: blue; }",
            0,
            Some(MediaViewport::new(400.0, 300.0)),
        );
        assert_eq!(recovered.len(), 1);
        assert_eq!(
            recovered[0].declarations[0].property,
            Property::Color(Color::rgb(0, 0, 255))
        );

        let mut nested = String::new();
        for _ in 0..=super::MAX_MEDIA_NESTING {
            nested.push_str("@media screen {");
        }
        nested.push_str("#target { color: red; }");
        for _ in 0..=super::MAX_MEDIA_NESTING {
            nested.push('}');
        }
        assert!(
            parse_stylesheet_for_viewport(&nested, 0, Some(MediaViewport::new(400.0, 300.0)),)
                .is_empty()
        );
    }

    #[test]
    fn stylesheet_input_and_author_rule_counts_are_bounded() {
        assert!(parse_stylesheet(&" ".repeat(super::MAX_STYLESHEET_BYTES + 1), 0).is_empty());
        let source = "#target { color: red; }".repeat(super::MAX_AUTHOR_RULES + 1);
        assert_eq!(parse_stylesheet(&source, 0).len(), super::MAX_AUTHOR_RULES);
    }

    #[test]
    fn general_sibling_selector_slots_are_bounded_and_overflow_discards_the_whole_rule() {
        let mut source = String::new();
        for index in 0..super::MAX_GENERAL_SIBLING_SELECTORS {
            source.push_str(&format!(
                ".before{index} ~ .target{index} {{ color: red; }}"
            ));
        }
        source.push_str(".before-overflow ~ .target-overflow, .otherwise-valid { color: blue; }");
        let mut rules = parse_stylesheet(&source, 0);

        assert_eq!(
            super::assign_general_sibling_slots(&mut rules),
            super::MAX_GENERAL_SIBLING_SELECTORS
        );
        assert_eq!(rules.len(), super::MAX_GENERAL_SIBLING_SELECTORS);
        for (slot, rule) in rules.iter().enumerate() {
            assert_eq!(rule.selectors[0].general_sibling_slot, Some(slot as u8));
        }
        assert!(
            !rules
                .iter()
                .flat_map(|rule| &rule.selectors)
                .any(|selector| match selector.index_key() {
                    super::SelectorIndexKey::Class(class) => class == "otherwise-valid",
                    _ => false,
                })
        );
    }

    #[test]
    fn general_sibling_prefix_mask_allocates_only_after_a_prefix_matches() {
        let mut rules = parse_stylesheet(".marker ~ .target { color: red; }", 0);
        assert_eq!(super::assign_general_sibling_slots(&mut rules), 1);
        let prefix_index = super::GeneralSiblingPrefixIndex::new(&rules);
        let node_with_class = |document: &Document, class: &str| {
            document
                .node_ids()
                .find(|&node_id| {
                    matches!(
                        document.node(node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element))
                            if element.attributes.iter().any(|attribute| {
                                attribute.name.eq_ignore_ascii_case("class")
                                    && attribute.value.split_ascii_whitespace().any(|value| value == class)
                            })
                    )
                })
                .unwrap()
        };

        let miss_document = acro_html::parse("<div><span class='target'></span></div>").unwrap();
        let mut miss_scratch = SelectorMatchScratch::default();
        for node_id in miss_document.node_ids() {
            let Some(NodeKind::Element(element)) =
                miss_document.node(node_id).map(|node| node.kind())
            else {
                continue;
            };
            prefix_index.mark_prefix_matches(&miss_document, node_id, element, &mut miss_scratch);
        }
        let miss_target = node_with_class(&miss_document, "target");
        assert!(miss_scratch.general_sibling_prefix_masks.is_empty());
        assert!(!miss_scratch.has_previous_general_sibling(&miss_document, miss_target, 0));

        let hit_document =
            acro_html::parse("<div><span class='marker'></span><span class='target'></span></div>")
                .unwrap();
        let mut hit_scratch = SelectorMatchScratch::default();
        for node_id in hit_document.node_ids() {
            let Some(NodeKind::Element(element)) =
                hit_document.node(node_id).map(|node| node.kind())
            else {
                continue;
            };
            prefix_index.mark_prefix_matches(&hit_document, node_id, element, &mut hit_scratch);
        }
        let hit_target = node_with_class(&hit_document, "target");
        assert_eq!(
            hit_scratch.general_sibling_prefix_masks.len(),
            hit_document.len()
        );
        assert!(hit_scratch.has_previous_general_sibling(&hit_document, hit_target, 0));
    }

    #[test]
    fn parses_ancestor_adjacent_and_first_child_selector_chains() {
        let selector = parse_selector(" main .card > span#focus ").unwrap();

        assert_eq!(selector.compounds.len(), 3);
        assert_eq!(
            selector.combinators,
            [Combinator::Descendant, Combinator::Child]
        );
        assert_eq!(selector.specificity(), super::Specificity(1, 1, 2));

        let adjacent = parse_selector("main .card > span#focus + em.note").unwrap();
        assert_eq!(adjacent.compounds.len(), 4);
        assert_eq!(
            adjacent.combinators,
            [
                Combinator::Descendant,
                Combinator::Child,
                Combinator::AdjacentSibling
            ]
        );
        assert_eq!(adjacent.specificity(), super::Specificity(1, 2, 3));
        assert_eq!(
            parse_selector(".before+span.target").unwrap().combinators,
            [Combinator::AdjacentSibling]
        );
        assert_eq!(
            parse_selector("div:nth-child(2n + 1) + span")
                .unwrap()
                .combinators,
            [Combinator::AdjacentSibling]
        );
        assert_eq!(
            parse_selector("div:nth-last-child(2n + 1) + span")
                .unwrap()
                .combinators,
            [Combinator::AdjacentSibling]
        );
        let general_sibling = parse_selector("main .before + .prefix ~ span.target").unwrap();
        assert_eq!(general_sibling.compounds.len(), 4);
        assert_eq!(
            general_sibling.combinators,
            [
                Combinator::Descendant,
                Combinator::AdjacentSibling,
                Combinator::GeneralSibling,
            ]
        );
        assert_eq!(general_sibling.specificity(), super::Specificity(0, 3, 2));
        assert!(parse_selector(".before ~ .target + em").is_none());
        assert!(parse_selector(".before ~ .target ~ em").is_none());
        assert!(parse_selector(".before ~").is_none());
        assert_eq!(
            parse_selector(".before[data-kind~='primary'] ~ .target")
                .unwrap()
                .combinators,
            [Combinator::GeneralSibling]
        );

        let first_child =
            parse_selector("main .card:FIRST-CHILD > span#focus:first-child").unwrap();
        assert_eq!(first_child.compounds.len(), 3);
        assert_eq!(first_child.specificity(), super::Specificity(1, 3, 2));
        assert_eq!(first_child.compounds[1].first_child_count, 1);
        assert_eq!(first_child.compounds[2].first_child_count, 1);
        let last_child = parse_selector("main .card:LAST-CHILD > span#focus:last-child").unwrap();
        assert_eq!(last_child.compounds.len(), 3);
        assert_eq!(last_child.specificity(), super::Specificity(1, 3, 2));
        assert_eq!(last_child.compounds[1].last_child_count, 1);
        assert_eq!(last_child.compounds[2].last_child_count, 1);
        let only_child = parse_selector("main .card:ONLY-CHILD > span#focus:only-child").unwrap();
        assert_eq!(only_child.compounds.len(), 3);
        assert_eq!(only_child.specificity(), super::Specificity(1, 3, 2));
        assert_eq!(only_child.compounds[1].only_child_count, 1);
        assert_eq!(only_child.compounds[2].only_child_count, 1);
        let empty = parse_selector("main .card:EMPTY > span#focus:empty").unwrap();
        assert_eq!(empty.compounds.len(), 3);
        assert_eq!(empty.specificity(), super::Specificity(1, 3, 2));
        assert_eq!(empty.compounds[1].empty_count, 1);
        assert_eq!(empty.compounds[2].empty_count, 1);
        assert_eq!(
            parse_selector(":first-child:last-child:last-child")
                .unwrap()
                .specificity(),
            super::Specificity(0, 3, 0)
        );
        let repeated_empty = parse_selector("#target:empty:EMPTY").unwrap();
        assert_eq!(repeated_empty.compounds[0].empty_count, 2);
        assert_eq!(repeated_empty.specificity(), super::Specificity(1, 2, 0));
        let repeated_only_child = parse_selector("#target:only-child:ONLY-CHILD").unwrap();
        assert_eq!(repeated_only_child.compounds[0].only_child_count, 2);
        assert_eq!(
            repeated_only_child.specificity(),
            super::Specificity(1, 2, 0)
        );

        for source in [
            " > div",
            "div >",
            "div >> span",
            "+ span",
            "div +",
            "div ++ span",
            "div + span p",
            "div + span > p",
            "div + span + em",
            "div:empty()",
            "div:emptying",
            "div:nth-child()",
            "div:nth-child(3 n)",
            "div:nth-child(+ 2n)",
            "div:nth-child(+ 2)",
            "div:nth-child(10n+-1)",
            "div:nth-child(n +)",
            "div:nth-last-child()",
            "div:nth-last-child(3 n)",
            "div:nth-last-child(1n+9223372036854775808)",
            "div:nth-child(1n+9223372036854775808)",
            "div:nth-child(-9223372036854775809n)",
            "div:nth-child((2n+1))",
            "div:nth-childing(2)",
            "div::first-child",
            "div:first-child()",
            "div:first-childing",
            "div:last-child()",
            "div:last-childing",
            "div:only-child()",
            "div:only-childing",
            "div:root()",
            "div:rooting",
            "div:nth-last-childing(2)",
        ] {
            assert!(parse_selector(source).is_none(), "accepted {source:?}");
        }
        assert!(parse_selector("\u{00a0}main").is_none());
        assert!(parse_selector("\u{000b}main").is_none());
    }

    #[test]
    fn attribute_selector_parser_preserves_specificity_and_rejects_unsupported_forms() {
        let selector = parse_selector("button[data-role~='primary'][lang|=en]").unwrap();
        assert_eq!(selector.specificity(), super::Specificity(0, 2, 1));
        assert_eq!(selector.compounds[0].attribute_selectors.len(), 2);
        assert_eq!(
            parse_selector("[data-label=Mixed i]")
                .unwrap()
                .specificity(),
            super::Specificity(0, 1, 0)
        );

        for source in [
            "[data-label]junk",
            "[data-label=]",
            "[data-label~=two words]",
            "[data-label=Mixed x]",
            "[data-label=Mixed i s]",
            "[data-label=\"unterminated]",
            "[data-label=\"line\nbreak\"]",
            "[data-label=\"line\rbreak\"]",
            "[data-label=\"line\x0cbreak\"]",
            "[data-label=\"escaped\\\"quote\"]",
            "[data-label\\61=Mixed]",
            "[data-label=Ä]",
            "[näme]",
            "[xml|lang=en]",
            "[data-label!=Mixed]",
        ] {
            assert!(parse_selector(source).is_none(), "accepted {source:?}");
        }
    }

    #[test]
    fn negation_selector_parser_preserves_argument_specificity_and_rejects_complex_arguments() {
        for (source, specificity) in [
            ("div:not(.disabled)", super::Specificity(0, 1, 1)),
            ("#target:not(:nth-child(2))", super::Specificity(1, 1, 0)),
            (":not(#target):not([hidden])", super::Specificity(1, 1, 0)),
            (":not(*)", super::Specificity(0, 0, 0)),
            (":NOT( .disabled )", super::Specificity(0, 1, 0)),
            ("div:not([data-label='a)b,c'])", super::Specificity(0, 1, 1)),
            ("div:not(:first-child)", super::Specificity(0, 1, 1)),
            ("div:not(:only-child)", super::Specificity(0, 1, 1)),
            ("div:not(:target)", super::Specificity(0, 1, 1)),
            (":root", super::Specificity(0, 1, 0)),
            ("html:root", super::Specificity(0, 1, 1)),
            (":root:root", super::Specificity(0, 2, 0)),
            (":not(:root)", super::Specificity(0, 1, 0)),
        ] {
            assert_eq!(
                parse_selector(source).unwrap().specificity(),
                specificity,
                "{source}"
            );
        }
        assert_eq!(
            parse_stylesheet(":not([data-label='a,b']) { color: red; }", 0).len(),
            1
        );

        for source in [
            ":not()",
            ":not(.a.b)",
            ":not(div.foo)",
            ":not(*.foo)",
            ":not(.a, .b)",
            ":not(.a .b)",
            ":not(.a > .b)",
            ":not(:not(.a))",
            ":not(::before)",
            ":not(:nth-child(2",
            ":not([data-label='unterminated])",
        ] {
            assert!(parse_selector(source).is_none(), "accepted {source:?}");
        }

        assert!(parse_stylesheet(".valid, .target:not(.a.b) { color: red; }", 0).is_empty());
        assert!(parse_stylesheet(".valid, .target:only-childing { color: red; }", 0).is_empty());
        assert!(parse_stylesheet(".valid, .target:rooting { color: red; }", 0).is_empty());
    }

    #[test]
    fn hover_selector_parser_preserves_specificity_and_negation() {
        for (source, specificity) in [
            (":hover", super::Specificity(0, 1, 0)),
            ("button:hover", super::Specificity(0, 1, 1)),
            (".target:hover:hover", super::Specificity(0, 3, 0)),
            (":not(:hover)", super::Specificity(0, 1, 0)),
        ] {
            assert_eq!(
                parse_selector(source).unwrap().specificity(),
                specificity,
                "{source}"
            );
        }
        assert!(parse_selector(":hover()").is_none());
        assert!(parse_selector(":hovering").is_none());
    }

    #[test]
    fn focus_within_selector_parser_preserves_specificity_and_negation() {
        for (source, specificity) in [
            (":focus-within", super::Specificity(0, 1, 0)),
            ("button:FOCUS-WITHIN", super::Specificity(0, 1, 1)),
            (
                ".target:focus-within:focus-within",
                super::Specificity(0, 3, 0),
            ),
            (":not(:focus-within)", super::Specificity(0, 1, 0)),
        ] {
            assert_eq!(
                parse_selector(source).unwrap().specificity(),
                specificity,
                "{source}"
            );
        }
        assert!(parse_selector(":focus-within()").is_none());
        assert!(parse_selector(":focus-within-parent").is_none());
    }

    #[test]
    fn focus_visible_selector_parser_preserves_specificity_and_negation() {
        for (source, specificity) in [
            (":focus-visible", super::Specificity(0, 1, 0)),
            ("button:FOCUS-VISIBLE", super::Specificity(0, 1, 1)),
            (
                ".target:focus-visible:focus-visible",
                super::Specificity(0, 3, 0),
            ),
            (":not(:focus-visible)", super::Specificity(0, 1, 0)),
        ] {
            assert_eq!(
                parse_selector(source).unwrap().specificity(),
                specificity,
                "{source}"
            );
        }
        assert!(parse_selector(":focus-visible()").is_none());
        assert!(parse_selector(":focus-visible-parent").is_none());
    }

    #[test]
    fn active_selector_parser_preserves_specificity_and_negation() {
        for (source, specificity) in [
            (":active", super::Specificity(0, 1, 0)),
            ("button:ACTIVE", super::Specificity(0, 1, 1)),
            (".target:active:active", super::Specificity(0, 3, 0)),
            (":not(:active)", super::Specificity(0, 1, 0)),
        ] {
            assert_eq!(
                parse_selector(source).unwrap().specificity(),
                specificity,
                "{source}"
            );
        }
        assert!(parse_selector(":active()").is_none());
        assert!(parse_selector(":activer").is_none());
    }

    #[test]
    fn link_state_selector_parser_preserves_specificity_and_negation() {
        for (source, specificity) in [
            (":link", super::Specificity(0, 1, 0)),
            ("A:LiNk", super::Specificity(0, 1, 1)),
            (".target:link:LINK", super::Specificity(0, 3, 0)),
            (":visited", super::Specificity(0, 1, 0)),
            ("a:VISITED", super::Specificity(0, 1, 1)),
            (":not(:link)", super::Specificity(0, 1, 0)),
            (":not(:visited)", super::Specificity(0, 1, 0)),
        ] {
            assert_eq!(
                parse_selector(source).unwrap().specificity(),
                specificity,
                "{source}"
            );
        }
        assert!(parse_selector(":link()").is_none());
        assert!(parse_selector(":linking").is_none());
        assert!(parse_selector(":visited()").is_none());
        assert!(parse_selector(":visitedmore").is_none());
    }

    #[test]
    fn enabled_disabled_selector_parser_preserves_specificity_and_negation() {
        for (source, specificity) in [
            (":enabled", super::Specificity(0, 1, 0)),
            ("button:ENABLED", super::Specificity(0, 1, 1)),
            (".target:enabled:enabled", super::Specificity(0, 3, 0)),
            (":disabled", super::Specificity(0, 1, 0)),
            ("input:DISABLED", super::Specificity(0, 1, 1)),
            (".target:disabled:disabled", super::Specificity(0, 3, 0)),
            (":not(:enabled)", super::Specificity(0, 1, 0)),
            (":not(:disabled)", super::Specificity(0, 1, 0)),
        ] {
            assert_eq!(
                parse_selector(source).unwrap().specificity(),
                specificity,
                "{source}"
            );
        }
        for source in [
            ":enabled()",
            ":enable",
            ":enablement",
            ":disabled()",
            ":disable",
            ":disabler",
        ] {
            assert!(parse_selector(source).is_none(), "accepted {source:?}");
        }
    }

    #[test]
    fn checked_selector_parser_preserves_specificity_and_negation() {
        for (source, specificity) in [
            (":checked", super::Specificity(0, 1, 0)),
            ("input:CHECKED", super::Specificity(0, 1, 1)),
            (".target:checked:CHECKED", super::Specificity(0, 3, 0)),
            ("input:not(:checked)", super::Specificity(0, 1, 1)),
            (":not(:checked)", super::Specificity(0, 1, 0)),
            (":indeterminate", super::Specificity(0, 1, 0)),
            ("input:INDETERMINATE", super::Specificity(0, 1, 1)),
            (
                ".target:indeterminate:INDETERMINATE",
                super::Specificity(0, 3, 0),
            ),
            ("input:not(:indeterminate)", super::Specificity(0, 1, 1)),
            (":not(:indeterminate)", super::Specificity(0, 1, 0)),
        ] {
            assert_eq!(
                parse_selector(source).unwrap().specificity(),
                specificity,
                "{source}"
            );
        }
        for source in [
            ":checked()",
            ":checkeding",
            ":not(:checked:checked)",
            ":indeterminate()",
            ":indeterminateing",
            ":not(:indeterminate:indeterminate)",
        ] {
            assert!(parse_selector(source).is_none(), "accepted {source:?}");
        }
    }

    #[test]
    fn required_selector_parser_preserves_specificity_and_negation() {
        for (source, specificity) in [
            (":required", super::Specificity(0, 1, 0)),
            ("input:REQUIRED", super::Specificity(0, 1, 1)),
            (".target:required:required", super::Specificity(0, 3, 0)),
            ("input:not(:required)", super::Specificity(0, 1, 1)),
            (":not(:required)", super::Specificity(0, 1, 0)),
        ] {
            assert_eq!(
                parse_selector(source).unwrap().specificity(),
                specificity,
                "{source}"
            );
        }
        for source in [
            ":required()",
            ":require",
            ":requiredness",
            ":not(:required:required)",
        ] {
            assert!(parse_selector(source).is_none(), "accepted {source:?}");
        }
    }

    #[test]
    fn placeholder_shown_selector_parser_preserves_specificity_and_negation() {
        for (source, specificity) in [
            (":placeholder-shown", super::Specificity(0, 1, 0)),
            ("input:PLACEHOLDER-SHOWN", super::Specificity(0, 1, 1)),
            (
                ".target:placeholder-shown:placeholder-shown",
                super::Specificity(0, 3, 0),
            ),
            ("input:not(:placeholder-shown)", super::Specificity(0, 1, 1)),
            (":not(:placeholder-shown)", super::Specificity(0, 1, 0)),
        ] {
            assert_eq!(
                parse_selector(source).unwrap().specificity(),
                specificity,
                "{source}"
            );
        }
        for source in [
            ":placeholder-shown()",
            ":placeholder",
            ":placeholder-showning",
            ":not(:placeholder-shown:placeholder-shown)",
        ] {
            assert!(parse_selector(source).is_none(), "accepted {source:?}");
        }
    }

    #[test]
    fn placeholder_shown_matches_rendered_text_control_hints_only() {
        fn find(document: &Document, id: &str) -> acro_foundation::NodeId {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.eq_ignore_ascii_case("id") && attribute.value.as_ref() == id))
                })
                .unwrap_or_else(|| panic!("missing element #{id}"))
        }

        let mut document = acro_html::parse(
            "<input id='empty' placeholder='hint'><input id='empty-hint' placeholder=''><input id='filled' value='text' placeholder='hint'><input id='no-placeholder'><input id='checkbox' type='checkbox' placeholder='hint'><textarea id='textarea' placeholder='hint'></textarea><textarea id='textarea-empty-placeholder' placeholder=''></textarea><textarea id='textarea-filled' placeholder='hint'>text</textarea><textarea id='textarea-no-placeholder'></textarea>",
        )
        .unwrap();
        let placeholder_shown = parse_selector(":placeholder-shown").unwrap();
        let not_placeholder_shown = parse_selector(":not(:placeholder-shown)").unwrap();
        let mut scratch = SelectorMatchScratch::default();

        for id in [
            "empty",
            "empty-hint",
            "textarea",
            "textarea-empty-placeholder",
        ] {
            let node_id = find(&document, id);
            assert!(
                placeholder_shown.matches(&document, node_id, &mut scratch),
                "{id}"
            );
            assert!(
                !not_placeholder_shown.matches(&document, node_id, &mut scratch),
                "{id}"
            );
        }
        for id in [
            "filled",
            "no-placeholder",
            "checkbox",
            "textarea-filled",
            "textarea-no-placeholder",
        ] {
            let node_id = find(&document, id);
            assert!(
                !placeholder_shown.matches(&document, node_id, &mut scratch),
                "{id}"
            );
            assert!(
                not_placeholder_shown.matches(&document, node_id, &mut scratch),
                "{id}"
            );
        }

        let empty = find(&document, "empty");
        document.set_text_input_value(empty, "typed").unwrap();
        assert!(!placeholder_shown.matches(&document, empty, &mut scratch));
        document.set_text_input_value(empty, "").unwrap();
        assert!(placeholder_shown.matches(&document, empty, &mut scratch));

        let textarea = find(&document, "textarea");
        document.set_textarea_value(textarea, "typed").unwrap();
        assert!(!placeholder_shown.matches(&document, textarea, &mut scratch));
        document.set_textarea_value(textarea, "").unwrap();
        assert!(placeholder_shown.matches(&document, textarea, &mut scratch));
        document
            .remove_element_attribute(empty, "placeholder")
            .unwrap();
        assert!(!placeholder_shown.matches(&document, empty, &mut scratch));
        document
            .set_element_attribute_value(empty, "type", "checkbox")
            .unwrap();
        document
            .set_element_attribute_value(empty, "placeholder", "hint")
            .unwrap();
        assert!(!placeholder_shown.matches(&document, empty, &mut scratch));
        document
            .set_element_attribute_value(empty, "type", "text")
            .unwrap();
        assert!(placeholder_shown.matches(&document, empty, &mut scratch));
    }

    #[test]
    fn required_matches_only_controls_where_the_attribute_applies() {
        fn find(document: &Document, id: &str) -> acro_foundation::NodeId {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.eq_ignore_ascii_case("id") && attribute.value.as_ref() == id))
                })
                .unwrap_or_else(|| panic!("missing element #{id}"))
        }

        let mut document = acro_html::parse(
            "<input id='default-text' required='false'><input id='unknown-type' type='unknown' required><input id='text' type='text' required><input id='search' type='search' required><input id='tel' type='tel' required><input id='url' type='url' required><input id='email' type='email' required><input id='password' type='password' required><input id='date' type='date' required><input id='month' type='month' required><input id='week' type='week' required><input id='time' type='time' required><input id='datetime-local' type='datetime-local' required><input id='number' type='number' required><input id='checkbox' type='checkbox' required><input id='radio' type='radio' required><input id='file' type='file' required><input id='hidden' type='hidden' required><input id='range' type='range' required><input id='color' type='color' required><input id='submit' type='submit' required><input id='image' type='image' required><input id='reset' type='reset' required><input id='input-button' type='button' required><input id='type-change' type='hidden' required><input id='optional' type='text'><select id='select' required><option>Choice</option></select><textarea id='textarea' required></textarea><button id='button' required>Button</button><div id='non-control' required></div>",
        )
        .unwrap();
        let required = parse_selector(":required").unwrap();
        let not_required = parse_selector(":not(:required)").unwrap();
        let required_ids = [
            "default-text",
            "unknown-type",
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
            "select",
            "textarea",
        ];
        let not_required_ids = [
            "hidden",
            "range",
            "color",
            "submit",
            "image",
            "reset",
            "input-button",
            "type-change",
            "optional",
            "button",
            "non-control",
        ];
        let mut scratch = SelectorMatchScratch::default();

        for id in required_ids {
            let node_id = find(&document, id);
            assert!(required.matches(&document, node_id, &mut scratch), "{id}");
            assert!(
                !not_required.matches(&document, node_id, &mut scratch),
                "{id}"
            );
        }
        for id in not_required_ids {
            let node_id = find(&document, id);
            assert!(!required.matches(&document, node_id, &mut scratch), "{id}");
            assert!(
                not_required.matches(&document, node_id, &mut scratch),
                "{id}"
            );
        }

        let changing_type = find(&document, "type-change");
        document
            .set_element_attribute_value(changing_type, "type", "search")
            .unwrap();
        assert!(required.matches(&document, changing_type, &mut scratch));

        let mut stylesheet = String::from("input:required { color: red; }");
        for unused in 0..16 {
            stylesheet.push_str(&format!(".unused{unused} {{ color: blue; }}"));
        }
        let rules = parse_stylesheet(&stylesheet, 0);
        let index = RuleIndex::new(&rules);
        let checkbox = find(&document, "checkbox");
        let Some(NodeKind::Element(element)) = document.node(checkbox).map(|node| node.kind())
        else {
            unreachable!();
        };
        let mut candidates = Vec::new();
        assert!(index.candidate_rules(element, &mut candidates));
        assert_eq!(candidates, [0]);
        assert!(rules[0].selectors[0].matches(&document, checkbox, &mut scratch));
    }

    #[test]
    fn optional_selector_parser_preserves_specificity_and_negation() {
        for (source, specificity) in [
            (":optional", super::Specificity(0, 1, 0)),
            ("input:OPTIONAL", super::Specificity(0, 1, 1)),
            (".target:optional:optional", super::Specificity(0, 3, 0)),
            ("input:not(:optional)", super::Specificity(0, 1, 1)),
            (":not(:optional)", super::Specificity(0, 1, 0)),
        ] {
            assert_eq!(
                parse_selector(source).unwrap().specificity(),
                specificity,
                "{source}"
            );
        }
        for source in [
            ":optional()",
            ":optiona",
            ":optionality",
            ":not(:optional:optional)",
        ] {
            assert!(parse_selector(source).is_none(), "accepted {source:?}");
        }
    }

    #[test]
    fn optional_matches_only_controls_where_required_applies_without_the_attribute() {
        fn find(document: &Document, id: &str) -> acro_foundation::NodeId {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.eq_ignore_ascii_case("id") && attribute.value.as_ref() == id))
                })
                .unwrap_or_else(|| panic!("missing element #{id}"))
        }

        let eligible_types = [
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
        ];
        let excluded_types = [
            "hidden", "range", "color", "submit", "image", "reset", "button",
        ];
        let mut html = String::from(
            "<input id='default'><input id='invalid-type' type='unknown'><input id='empty-type' type=''>",
        );
        for (index, input_type) in eligible_types.iter().enumerate() {
            let input_type = if index == 1 { "SeArCh" } else { input_type };
            html.push_str(&format!(
                "<input id='eligible-{index}' type='{input_type}'>"
            ));
        }
        for (index, input_type) in excluded_types.iter().enumerate() {
            html.push_str(&format!(
                "<input id='ineligible-{index}' type='{input_type}'>"
            ));
        }
        html.push_str(
            "<input id='type-change' type='hidden'><input id='required-default' required='false'><input id='required-invalid' type='unknown' required><input id='required-search' type='search' required><input id='required-hidden' type='hidden' required><select id='select'></select><select id='required-select' required></select><textarea id='textarea'></textarea><textarea id='required-textarea' required></textarea><button id='button'></button><div id='non-control'></div>",
        );
        let mut document = acro_html::parse(&html).unwrap();
        let optional = parse_selector(":optional").unwrap();
        let not_optional = parse_selector(":not(:optional)").unwrap();
        let mut scratch = SelectorMatchScratch::default();

        let mut optional_ids = vec![
            "default".to_owned(),
            "invalid-type".to_owned(),
            "empty-type".to_owned(),
            "select".to_owned(),
            "textarea".to_owned(),
        ];
        optional_ids.extend((0..eligible_types.len()).map(|index| format!("eligible-{index}")));
        let mut not_optional_ids = [
            "required-default",
            "required-invalid",
            "required-search",
            "required-hidden",
            "required-select",
            "required-textarea",
            "button",
            "non-control",
        ]
        .map(str::to_owned)
        .to_vec();
        not_optional_ids
            .extend((0..excluded_types.len()).map(|index| format!("ineligible-{index}")));

        for id in optional_ids {
            let node_id = find(&document, &id);
            assert!(optional.matches(&document, node_id, &mut scratch), "{id}");
            assert!(
                !not_optional.matches(&document, node_id, &mut scratch),
                "{id}"
            );
        }
        for id in not_optional_ids {
            let node_id = find(&document, &id);
            assert!(!optional.matches(&document, node_id, &mut scratch), "{id}");
            assert!(
                not_optional.matches(&document, node_id, &mut scratch),
                "{id}"
            );
        }

        let changing_type = find(&document, "type-change");
        assert!(!optional.matches(&document, changing_type, &mut scratch));
        document
            .set_element_attribute_value(changing_type, "type", "SeArCh")
            .unwrap();
        assert!(optional.matches(&document, changing_type, &mut scratch));

        let mut stylesheet = String::from("input:optional { color: red; }");
        for unused in 0..16 {
            stylesheet.push_str(&format!(".unused{unused} {{ color: blue; }}"));
        }
        let rules = parse_stylesheet(&stylesheet, 0);
        let index = RuleIndex::new(&rules);
        let eligible_input = find(&document, "eligible-0");
        let Some(NodeKind::Element(element)) =
            document.node(eligible_input).map(|node| node.kind())
        else {
            unreachable!();
        };
        let mut candidates = Vec::new();
        assert!(index.candidate_rules(element, &mut candidates));
        assert_eq!(candidates, [0]);
        assert!(rules[0].selectors[0].matches(&document, eligible_input, &mut scratch));
    }

    #[test]
    fn read_only_and_read_write_match_mutable_text_inputs_and_their_complement() {
        fn find(document: &Document, id: &str) -> acro_foundation::NodeId {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.eq_ignore_ascii_case("id") && attribute.value.as_ref() == id))
                })
                .unwrap_or_else(|| panic!("missing element #{id}"))
        }

        for (source, specificity) in [
            (":read-only", super::Specificity(0, 1, 0)),
            ("input:READ-WRITE", super::Specificity(0, 1, 1)),
            (".target:read-only:read-write", super::Specificity(0, 3, 0)),
            ("input:not(:read-only)", super::Specificity(0, 1, 1)),
            (":not(:read-write)", super::Specificity(0, 1, 0)),
        ] {
            assert_eq!(
                parse_selector(source).unwrap().specificity(),
                specificity,
                "{source}"
            );
        }
        for source in [":read-only()", ":readwrite", ":not(:read-only:read-write)"] {
            assert!(parse_selector(source).is_none(), "accepted {source:?}");
        }

        let mut document = acro_html::parse(
            "<fieldset id='fieldset-disabled' disabled><legend><span><input id='legend-editable'><textarea id='legend-textarea'></textarea></span></legend><input id='fieldset-disabled-input'><textarea id='fieldset-disabled-textarea'></textarea></fieldset><input id='editable'><input id='readonly' readonly='false'><input id='disabled' disabled><input id='unsupported' type='search'><textarea id='textarea'></textarea><textarea id='textarea-readonly' readonly='false'></textarea><textarea id='textarea-disabled' disabled></textarea><div id='plain'></div>",
        )
        .unwrap();
        let read_only = parse_selector(":read-only").unwrap();
        let read_write = parse_selector(":read-write").unwrap();
        let not_read_only = parse_selector(":not(:read-only)").unwrap();
        let not_read_write = parse_selector(":not(:read-write)").unwrap();
        let mut scratch = SelectorMatchScratch::default();

        for id in ["editable", "legend-editable", "legend-textarea", "textarea"] {
            let node_id = find(&document, id);
            assert!(!read_only.matches(&document, node_id, &mut scratch), "{id}");
            assert!(read_write.matches(&document, node_id, &mut scratch), "{id}");
            assert!(
                not_read_only.matches(&document, node_id, &mut scratch),
                "{id}"
            );
            assert!(
                !not_read_write.matches(&document, node_id, &mut scratch),
                "{id}"
            );
        }
        for id in [
            "fieldset-disabled",
            "fieldset-disabled-input",
            "fieldset-disabled-textarea",
            "readonly",
            "disabled",
            "unsupported",
            "textarea-readonly",
            "textarea-disabled",
            "plain",
        ] {
            let node_id = find(&document, id);
            assert!(read_only.matches(&document, node_id, &mut scratch), "{id}");
            assert!(
                !read_write.matches(&document, node_id, &mut scratch),
                "{id}"
            );
            assert!(
                !not_read_only.matches(&document, node_id, &mut scratch),
                "{id}"
            );
            assert!(
                not_read_write.matches(&document, node_id, &mut scratch),
                "{id}"
            );
        }

        let mut stylesheet =
            String::from("input:read-write { color: red; } textarea:read-write { color: green; }");
        for unused in 0..16 {
            stylesheet.push_str(&format!(".unused{unused} {{ color: blue; }}"));
        }
        let rules = parse_stylesheet(&stylesheet, 0);
        let index = RuleIndex::new(&rules);
        let editable = find(&document, "editable");
        let Some(NodeKind::Element(element)) = document.node(editable).map(|node| node.kind())
        else {
            unreachable!();
        };
        let mut candidates = Vec::new();
        assert!(index.candidate_rules(element, &mut candidates));
        assert_eq!(candidates, [0]);
        assert!(rules[0].selectors[0].matches(&document, editable, &mut scratch));
        let textarea = find(&document, "textarea");
        let Some(NodeKind::Element(element)) = document.node(textarea).map(|node| node.kind())
        else {
            unreachable!();
        };
        candidates.clear();
        assert!(index.candidate_rules(element, &mut candidates));
        assert_eq!(candidates, [1]);
        assert!(rules[1].selectors[0].matches(&document, textarea, &mut scratch));

        let changing_type = find(&document, "unsupported");
        assert!(read_only.matches(&document, changing_type, &mut scratch));
        document
            .set_element_attribute_value(changing_type, "type", "text")
            .unwrap();
        let mut scratch = SelectorMatchScratch::default();
        assert!(read_write.matches(&document, changing_type, &mut scratch));
        document
            .set_element_attribute_value(changing_type, "readonly", "false")
            .unwrap();
        let mut scratch = SelectorMatchScratch::default();
        assert!(read_only.matches(&document, changing_type, &mut scratch));
    }

    #[test]
    fn checked_matches_checkbox_and_radio_checked_attributes() {
        let document = acro_html::parse(
            "<form><input id='default-text-checked' checked='false'><input id='checkbox-unchecked' type='checkbox'><input id='checkbox-checked' TYPE='CHECKBOX' CHECKED='false'><input id='radio-checked' type='radio' checked><input id='other-type-checked' type='button' checked><button id='button-checked' checked><div id='non-control-checked' checked></div><select><option id='selected-option' selected>Selected</option></select><input id='disabled-checked' type='checkbox' checked disabled></form>",
        )
        .unwrap();
        let find = |id: &str| {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.eq_ignore_ascii_case("id") && attribute.value.as_ref() == id))
                })
                .unwrap_or_else(|| panic!("missing element #{id}"))
        };
        let checked = parse_selector(":checked").unwrap();
        let not_checked = parse_selector(":not(:checked)").unwrap();
        let expected_checked = [
            "checkbox-checked",
            "radio-checked",
            "selected-option",
            "disabled-checked",
        ];
        let expected_unchecked = [
            "default-text-checked",
            "checkbox-unchecked",
            "other-type-checked",
            "button-checked",
            "non-control-checked",
        ];
        let mut input_scratch = SelectorMatchScratch::default();
        assert!(checked.matches(&document, find("checkbox-checked"), &mut input_scratch));
        assert!(!input_scratch.checked_options_ready);
        assert!(input_scratch.checked_options.is_empty());
        let mut scratch = SelectorMatchScratch::default();

        for id in expected_checked {
            let node_id = find(id);
            assert!(checked.matches(&document, node_id, &mut scratch), "{id}");
            assert!(
                !not_checked.matches(&document, node_id, &mut scratch),
                "{id}"
            );
        }
        for id in expected_unchecked {
            let node_id = find(id);
            assert!(!checked.matches(&document, node_id, &mut scratch), "{id}");
            assert!(
                not_checked.matches(&document, node_id, &mut scratch),
                "{id}"
            );
        }

        let mut stylesheet = String::from("input:checked { color: red; }");
        for unused in 0..16 {
            stylesheet.push_str(&format!(".unused{unused} {{ color: blue; }}"));
        }
        let rules = parse_stylesheet(&stylesheet, 0);
        let index = RuleIndex::new(&rules);
        let checked_input = find("checkbox-checked");
        let Some(NodeKind::Element(element)) = document.node(checked_input).map(|node| node.kind())
        else {
            unreachable!();
        };
        let mut candidates = Vec::new();
        assert!(index.candidate_rules(element, &mut candidates));
        assert_eq!(candidates, [0]);
        assert!(rules[0].selectors[0].matches(&document, checked_input, &mut scratch));
    }

    #[test]
    fn checked_matches_live_checkbox_state_without_changing_attributes() {
        let mut document = acro_html::parse(
            "<input id='target' type='checkbox' checked><input id='unrelated' type='checkbox'>",
        )
        .unwrap();
        let find = |document: &Document, id: &str| {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.eq_ignore_ascii_case("id") && attribute.value.as_ref() == id))
                })
                .unwrap_or_else(|| panic!("missing element #{id}"))
        };
        let target = find(&document, "target");
        let unrelated = find(&document, "unrelated");
        let checked = parse_selector(":checked").unwrap();
        let not_checked = parse_selector(":not(:checked)").unwrap();
        let mut scratch = SelectorMatchScratch::default();

        assert_eq!(document.toggle_checkbox_checkedness(target), Ok(true));
        assert!(!checked.matches(&document, target, &mut scratch));
        assert!(not_checked.matches(&document, target, &mut scratch));
        assert!(!checked.matches(&document, unrelated, &mut scratch));

        assert_eq!(document.set_checkbox_checkedness(target, true), Ok(true));
        assert!(checked.matches(&document, target, &mut scratch));
        assert!(!not_checked.matches(&document, target, &mut scratch));
        assert!(matches!(
            document.node(target).map(|node| node.kind()),
            Some(NodeKind::Element(element))
                if element.attributes.iter().any(|attribute| attribute.name.as_ref() == "checked")
        ));
    }

    #[test]
    fn indeterminate_matches_live_checkbox_radio_and_progress_state() {
        let mut document = acro_html::parse(
            "<input id='checkbox' type='checkbox' checked><input id='radio-checked' type='radio' name='choice' checked><input id='radio-peer' type='radio' name='choice'><input id='radio-unnamed' type='radio'><input id='text' type='text'><progress id='progress'></progress><progress id='determinate' value='0'></progress>",
        )
        .unwrap();
        let find = |document: &Document, id: &str| {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.eq_ignore_ascii_case("id") && attribute.value.as_ref() == id))
                })
                .unwrap_or_else(|| panic!("missing element #{id}"))
        };
        let checkbox = find(&document, "checkbox");
        let radio_checked = find(&document, "radio-checked");
        let radio_peer = find(&document, "radio-peer");
        let radio_unnamed = find(&document, "radio-unnamed");
        let text = find(&document, "text");
        let progress = find(&document, "progress");
        let determinate = find(&document, "determinate");
        let indeterminate = parse_selector(":indeterminate").unwrap();
        let not_indeterminate = parse_selector(":not(:indeterminate)").unwrap();
        let checked = parse_selector(":checked").unwrap();
        let not_checked = parse_selector(":not(:checked)").unwrap();
        let mut scratch = SelectorMatchScratch::default();

        assert!(!indeterminate.matches(&document, checkbox, &mut scratch));
        assert!(not_indeterminate.matches(&document, checkbox, &mut scratch));
        assert!(checked.matches(&document, checkbox, &mut scratch));
        document.set_input_indeterminate(checkbox, true).unwrap();
        assert!(indeterminate.matches(&document, checkbox, &mut scratch));
        assert!(!not_indeterminate.matches(&document, checkbox, &mut scratch));
        assert!(!checked.matches(&document, checkbox, &mut scratch));
        assert!(not_checked.matches(&document, checkbox, &mut scratch));
        document.set_input_indeterminate(checkbox, false).unwrap();
        assert!(!indeterminate.matches(&document, checkbox, &mut scratch));
        assert!(checked.matches(&document, checkbox, &mut scratch));

        assert!(!indeterminate.matches(&document, radio_checked, &mut scratch));
        assert!(!indeterminate.matches(&document, radio_peer, &mut scratch));
        assert!(indeterminate.matches(&document, radio_unnamed, &mut scratch));
        document
            .set_radio_checkedness(radio_checked, false)
            .unwrap();
        assert!(indeterminate.matches(&document, radio_peer, &mut scratch));
        document.set_radio_checkedness(radio_checked, true).unwrap();
        assert!(!indeterminate.matches(&document, radio_peer, &mut scratch));

        assert!(indeterminate.matches(&document, progress, &mut scratch));
        assert!(!indeterminate.matches(&document, determinate, &mut scratch));
        document
            .remove_element_attribute(determinate, "value")
            .unwrap();
        assert!(indeterminate.matches(&document, determinate, &mut scratch));

        document.set_input_indeterminate(text, true).unwrap();
        assert!(!indeterminate.matches(&document, text, &mut scratch));
        document
            .set_element_attribute_value(text, "type", "CHECKBOX")
            .unwrap();
        assert!(indeterminate.matches(&document, text, &mut scratch));
        document
            .set_element_attribute_value(text, "type", "search")
            .unwrap();
        assert!(!indeterminate.matches(&document, text, &mut scratch));
    }

    #[test]
    fn checked_matches_live_radio_state_across_explicit_form_owners() {
        let mut document = acro_html::parse(
            "<form id='owner'><input id='inside' type='radio' name='choice' checked></form><input id='outside' type='radio' name='choice' form='owner'>",
        )
        .unwrap();
        let find = |document: &Document, id: &str| {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.eq_ignore_ascii_case("id") && attribute.value.as_ref() == id))
                })
                .unwrap_or_else(|| panic!("missing element #{id}"))
        };
        let inside = find(&document, "inside");
        let outside = find(&document, "outside");
        let checked = parse_selector(":checked").unwrap();
        let not_checked = parse_selector(":not(:checked)").unwrap();
        let mut scratch = SelectorMatchScratch::default();

        assert_eq!(document.input_checkedness(inside), Some(true));
        assert_eq!(document.input_checkedness(outside), Some(false));
        assert!(checked.matches(&document, inside, &mut scratch));
        assert!(not_checked.matches(&document, outside, &mut scratch));

        assert_eq!(document.set_radio_checkedness(outside, true), Ok(true));
        assert_eq!(document.input_checkedness(inside), Some(false));
        assert!(not_checked.matches(&document, inside, &mut scratch));
        assert!(checked.matches(&document, outside, &mut scratch));
    }

    #[test]
    fn checked_option_state_follows_initial_select_rules() {
        let document = acro_html::parse(
            "<select id='single-last'><option id='single-earlier' selected>Earlier</option><option id='single-explicit-last' selected>Last</option></select><select id='multiple' multiple><option id='multi-first' selected>First</option><option id='multi-second' selected='false'>Second</option><option id='multi-none'>None</option></select><select id='default'><option id='direct-disabled' disabled>Disabled</option><optgroup disabled><option id='group-disabled'>Group disabled</option></optgroup><optgroup><option id='default-enabled'>Enabled</option></optgroup></select><select><option id='omitted-size-option'>Default size</option></select><select size='1'><option id='size-one-option'>Size one</option></select><select size='2'><option id='size-two-option'>Size two</option></select><select size='0'><option id='size-zero-option'>Size zero</option></select><select size='invalid'><option id='size-invalid-option'>Invalid size falls back</option></select><select disabled><option id='disabled-select-option'>Disabled select</option></select><datalist><option id='datalist-selected' selected>Datalist</option></datalist><option id='orphan-selected' selected>Orphan</option>",
        )
        .unwrap();
        let find = |id: &str| {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.eq_ignore_ascii_case("id") && attribute.value.as_ref() == id))
                })
                .unwrap()
        };
        let checked = parse_selector(":checked").unwrap();
        let not_checked = parse_selector(":not(:checked)").unwrap();
        let expected_checked = [
            "single-explicit-last",
            "multi-first",
            "multi-second",
            "default-enabled",
            "omitted-size-option",
            "size-one-option",
            "size-invalid-option",
            "disabled-select-option",
            "datalist-selected",
            "orphan-selected",
        ];
        let expected_unchecked = [
            "single-earlier",
            "multi-none",
            "direct-disabled",
            "group-disabled",
            "size-two-option",
            "size-zero-option",
        ];
        let mut scratch = SelectorMatchScratch::default();

        for id in expected_checked {
            let node_id = find(id);
            assert!(checked.matches(&document, node_id, &mut scratch), "{id}");
            assert!(
                !not_checked.matches(&document, node_id, &mut scratch),
                "{id}"
            );
        }
        for id in expected_unchecked {
            let node_id = find(id);
            assert!(!checked.matches(&document, node_id, &mut scratch), "{id}");
            assert!(
                not_checked.matches(&document, node_id, &mut scratch),
                "{id}"
            );
        }

        let mut stylesheet = String::from("option:checked { color: red; }");
        for unused in 0..16 {
            stylesheet.push_str(&format!(".unused{unused} {{ color: blue; }}"));
        }
        let rules = parse_stylesheet(&stylesheet, 0);
        let index = RuleIndex::new(&rules);
        let selected_option = find("single-explicit-last");
        let Some(NodeKind::Element(element)) =
            document.node(selected_option).map(|node| node.kind())
        else {
            unreachable!();
        };
        let mut candidates = Vec::new();
        assert!(index.candidate_rules(element, &mut candidates));
        assert_eq!(candidates, [0]);
        assert!(rules[0].selectors[0].matches(&document, selected_option, &mut scratch));
    }

    #[test]
    fn checked_option_state_tracks_live_single_select_selection() {
        let mut document = acro_html::parse(
            "<select id='choices' size='2'><option id='first' selected>First</option><option id='second'>Second</option></select>",
        )
        .unwrap();
        let find = |id: &str| {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.eq_ignore_ascii_case("id") && attribute.value.as_ref() == id))
                })
                .unwrap_or_else(|| panic!("missing element #{id}"))
        };
        let select = find("choices");
        let first = find("first");
        let second = find("second");
        let checked = parse_selector(":checked").unwrap();
        let mut scratch = SelectorMatchScratch::default();

        assert!(checked.matches(&document, first, &mut scratch));
        assert!(!checked.matches(&document, second, &mut scratch));
        assert_eq!(document.set_select_selected_index(select, 1), Ok(true));

        let mut scratch = SelectorMatchScratch::default();
        assert!(!checked.matches(&document, first, &mut scratch));
        assert!(checked.matches(&document, second, &mut scratch));
        assert_eq!(document.set_select_selected_index(select, -1), Ok(true));

        let mut scratch = SelectorMatchScratch::default();
        assert!(!checked.matches(&document, first, &mut scratch));
        assert!(!checked.matches(&document, second, &mut scratch));
    }

    #[test]
    fn checked_group_option_state_tracks_live_single_select_selection() {
        let mut document = acro_html::parse(
            "<select id='choices' size='2'><option id='direct' selected>Direct</option><optgroup><option id='grouped' selected>Grouped</option></optgroup></select>",
        )
        .unwrap();
        let find = |id: &str| {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.eq_ignore_ascii_case("id") && attribute.value.as_ref() == id))
                })
                .unwrap_or_else(|| panic!("missing element #{id}"))
        };
        let select = find("choices");
        let direct = find("direct");
        let grouped = find("grouped");
        let checked = parse_selector(":checked").unwrap();
        let mut scratch = SelectorMatchScratch::default();

        assert!(!checked.matches(&document, direct, &mut scratch));
        assert!(checked.matches(&document, grouped, &mut scratch));
        assert_eq!(document.set_select_selected_index(select, 0), Ok(true));

        let mut scratch = SelectorMatchScratch::default();
        assert!(checked.matches(&document, direct, &mut scratch));
        assert!(!checked.matches(&document, grouped, &mut scratch));
        assert_eq!(document.set_select_selected_index(select, 1), Ok(true));

        let mut scratch = SelectorMatchScratch::default();
        assert!(!checked.matches(&document, direct, &mut scratch));
        assert!(checked.matches(&document, grouped, &mut scratch));
    }

    #[test]
    fn checked_option_lists_skip_malformed_nested_subtrees() {
        let mut document = Document::new();
        let outer_select = document
            .create_element("select", vec![Attribute::new("size", "1")])
            .unwrap();
        document
            .append_child(document.root(), outer_select)
            .unwrap();
        let outer_default = document
            .create_element("option", vec![Attribute::new("id", "outer-default")])
            .unwrap();
        document.append_child(outer_select, outer_default).unwrap();

        let nested_select = document.create_element("select", Vec::new()).unwrap();
        document.append_child(outer_select, nested_select).unwrap();
        let nested_selected = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "nested-select-option"),
                    Attribute::new("selected", ""),
                ],
            )
            .unwrap();
        document
            .append_child(nested_select, nested_selected)
            .unwrap();

        let datalist = document.create_element("datalist", Vec::new()).unwrap();
        document.append_child(outer_select, datalist).unwrap();
        let datalist_selected = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "datalist-option"),
                    Attribute::new("selected", ""),
                ],
            )
            .unwrap();
        document.append_child(datalist, datalist_selected).unwrap();

        let horizontal_rule = document.create_element("hr", Vec::new()).unwrap();
        document
            .append_child(outer_select, horizontal_rule)
            .unwrap();
        let horizontal_rule_selected = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "hr-option"),
                    Attribute::new("selected", ""),
                ],
            )
            .unwrap();
        document
            .append_child(horizontal_rule, horizontal_rule_selected)
            .unwrap();

        let outer_group = document.create_element("optgroup", Vec::new()).unwrap();
        document.append_child(outer_select, outer_group).unwrap();
        let wrapper = document.create_element("div", Vec::new()).unwrap();
        document.append_child(outer_group, wrapper).unwrap();
        let nested_group = document.create_element("optgroup", Vec::new()).unwrap();
        document.append_child(wrapper, nested_group).unwrap();
        let nested_group_selected = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "nested-group-option"),
                    Attribute::new("selected", ""),
                ],
            )
            .unwrap();
        document
            .append_child(nested_group, nested_group_selected)
            .unwrap();

        let containing_option = document.create_element("option", Vec::new()).unwrap();
        document
            .append_child(outer_select, containing_option)
            .unwrap();
        let nested_option_selected = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "nested-option"),
                    Attribute::new("selected", ""),
                ],
            )
            .unwrap();
        document
            .append_child(containing_option, nested_option_selected)
            .unwrap();
        let outer_last = document
            .create_element("option", vec![Attribute::new("id", "outer-last")])
            .unwrap();
        document.append_child(outer_select, outer_last).unwrap();

        let checked = parse_selector(":checked").unwrap();
        let matches = |node_id, scratch: &mut SelectorMatchScratch| {
            checked.matches(&document, node_id, scratch)
        };
        let mut scratch = SelectorMatchScratch::default();
        assert!(matches(outer_default, &mut scratch));
        assert!(!matches(outer_last, &mut scratch));
        assert!(matches(nested_selected, &mut scratch));
        assert!(matches(datalist_selected, &mut scratch));
        assert!(matches(horizontal_rule_selected, &mut scratch));
        assert!(matches(nested_group_selected, &mut scratch));
        assert!(matches(nested_option_selected, &mut scratch));
    }

    #[test]
    fn dirty_checked_state_preserves_malformed_wrapper_attribute_reconciliation() {
        let mut document = Document::new();
        let select = document
            .create_element("select", vec![Attribute::new("size", "2")])
            .unwrap();
        let direct = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "direct"),
                    Attribute::new("selected", ""),
                ],
            )
            .unwrap();
        let wrapper = document.create_element("div", Vec::new()).unwrap();
        let wrapped_first = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "wrapped-first"),
                    Attribute::new("selected", ""),
                ],
            )
            .unwrap();
        let wrapped_last = document
            .create_element(
                "option",
                vec![
                    Attribute::new("id", "wrapped-last"),
                    Attribute::new("selected", ""),
                ],
            )
            .unwrap();
        document.append_child(document.root(), select).unwrap();
        document.append_child(select, direct).unwrap();
        document.append_child(select, wrapper).unwrap();
        document.append_child(wrapper, wrapped_first).unwrap();
        document.append_child(wrapper, wrapped_last).unwrap();

        assert_eq!(document.set_select_selected_index(select, -1), Ok(true));

        let checked = parse_selector(":checked").unwrap();
        let mut scratch = SelectorMatchScratch::default();
        assert!(!checked.matches(&document, direct, &mut scratch));
        assert!(!checked.matches(&document, wrapped_first, &mut scratch));
        assert!(checked.matches(&document, wrapped_last, &mut scratch));
    }

    #[test]
    fn enabled_disabled_match_html_control_state_and_selective_candidates() {
        let document = acro_html::parse(
            "<form><button id='button-enabled'>Button</button><button id='button-disabled' disabled='false'>Disabled button</button><input id='input-enabled'><input id='input-disabled' disabled><select id='select-enabled'><option id='option-enabled'>Enabled option</option><optgroup id='group-enabled'><option id='group-option-enabled'>Grouped option</option></optgroup></select><select id='select-disabled' disabled><optgroup id='group-select-disabled'><option id='option-select-disabled'>Disabled by select</option></optgroup></select><select><optgroup id='group-disabled' disabled><option id='option-group-disabled'>Disabled by group</option></optgroup><option id='option-disabled' disabled>Directly disabled</option></select><textarea id='textarea-enabled'></textarea><textarea id='textarea-disabled' disabled></textarea><fieldset id='fieldset-enabled'><input id='fieldset-child-enabled'></fieldset><fieldset id='fieldset-disabled' disabled><legend><input id='legend-enabled'><fieldset id='legend-fieldset-enabled'><input id='legend-fieldset-child-enabled'></fieldset></legend><legend><input id='second-legend-disabled'></legend><select id='fieldset-select-disabled'><option id='fieldset-option-disabled'>Disabled by fieldset</option></select><input id='fieldset-child-disabled'><fieldset id='nested-fieldset-disabled'><legend><input id='nested-legend-still-disabled'></legend><input id='nested-child-disabled'></fieldset></fieldset><div id='not-a-control'>Plain</div></form>",
        )
        .unwrap();
        let find = |id: &str| {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| attribute.name.eq_ignore_ascii_case("id") && attribute.value.as_ref() == id))
                })
                .unwrap()
        };
        let mut scratch = SelectorMatchScratch::default();
        let enabled = parse_selector(":enabled").unwrap();
        let disabled = parse_selector(":disabled").unwrap();
        let not_disabled = parse_selector(":not(:disabled)").unwrap();
        let mut direct_disabled_scratch = SelectorMatchScratch::default();
        assert!(disabled.matches(
            &document,
            find("button-disabled"),
            &mut direct_disabled_scratch
        ));
        assert!(!direct_disabled_scratch.disabled_state_ready);
        let non_control = find("not-a-control");
        assert!(!enabled.matches(&document, non_control, &mut scratch));
        assert!(!disabled.matches(&document, non_control, &mut scratch));
        assert!(not_disabled.matches(&document, non_control, &mut scratch));
        assert!(!scratch.disabled_state_ready);
        let expected_enabled = [
            "button-enabled",
            "input-enabled",
            "select-enabled",
            "option-enabled",
            "group-enabled",
            "group-option-enabled",
            "textarea-enabled",
            "fieldset-enabled",
            "fieldset-child-enabled",
            "legend-enabled",
            "legend-fieldset-enabled",
            "legend-fieldset-child-enabled",
        ];
        let expected_disabled = [
            "button-disabled",
            "input-disabled",
            "select-disabled",
            "group-select-disabled",
            "option-select-disabled",
            "group-disabled",
            "option-group-disabled",
            "option-disabled",
            "textarea-disabled",
            "fieldset-disabled",
            "fieldset-child-disabled",
            "nested-fieldset-disabled",
            "nested-legend-still-disabled",
            "nested-child-disabled",
            "second-legend-disabled",
            "fieldset-select-disabled",
            "fieldset-option-disabled",
        ];

        for id in expected_enabled {
            let node_id = find(id);
            assert!(enabled.matches(&document, node_id, &mut scratch), "{id}");
            assert!(!disabled.matches(&document, node_id, &mut scratch), "{id}");
            assert!(
                not_disabled.matches(&document, node_id, &mut scratch),
                "{id}"
            );
        }
        for id in expected_disabled {
            let node_id = find(id);
            assert!(!enabled.matches(&document, node_id, &mut scratch), "{id}");
            assert!(disabled.matches(&document, node_id, &mut scratch), "{id}");
            assert!(
                !not_disabled.matches(&document, node_id, &mut scratch),
                "{id}"
            );
        }
        assert!(!enabled.matches(&document, non_control, &mut scratch));
        assert!(!disabled.matches(&document, non_control, &mut scratch));
        assert!(not_disabled.matches(&document, non_control, &mut scratch));

        assert!(scratch.disabled_state_ready);
        assert_eq!(
            scratch.disabled_fieldset_ancestors.len(),
            document.len().div_ceil(64)
        );
        assert_eq!(
            scratch.nearest_disabled_select_ancestors.len(),
            document.len().div_ceil(64)
        );
        assert_eq!(
            scratch.nearest_disabled_optgroup_ancestors.len(),
            document.len().div_ceil(64)
        );

        let rules = parse_stylesheet(
            "button:disabled { color: red; } .unused0 { color: blue; } .unused1 { color: blue; } .unused2 { color: blue; } .unused3 { color: blue; } .unused4 { color: blue; } .unused5 { color: blue; } .unused6 { color: blue; } .unused7 { color: blue; } .unused8 { color: blue; } .unused9 { color: blue; } .unused10 { color: blue; } .unused11 { color: blue; } .unused12 { color: blue; } .unused13 { color: blue; } .unused14 { color: blue; } .unused15 { color: blue; }",
            0,
        );
        let index = RuleIndex::new(&rules);
        let mut candidates = Vec::new();
        let disabled_button = find("button-disabled");
        let Some(NodeKind::Element(element)) =
            document.node(disabled_button).map(|node| node.kind())
        else {
            unreachable!();
        };
        assert!(index.candidate_rules(element, &mut candidates));
        assert_eq!(candidates, [0]);
        assert!(rules[0].selectors[0].matches(&document, disabled_button, &mut scratch));
    }

    #[test]
    fn enabled_disabled_uses_nearest_select_and_optgroup_in_malformed_trees() {
        let mut document = Document::new();
        let create_element = |document: &mut Document, tag: &str, disabled: bool| {
            let attributes = if disabled {
                vec![acro_dom::Attribute::new("disabled", "")]
            } else {
                Vec::new()
            };
            document.create_element(tag, attributes).unwrap()
        };
        let outer_select = create_element(&mut document, "select", true);
        document
            .append_child(document.root(), outer_select)
            .unwrap();
        let inner_select = create_element(&mut document, "select", false);
        document.append_child(outer_select, inner_select).unwrap();
        let direct_option = create_element(&mut document, "option", false);
        document.append_child(inner_select, direct_option).unwrap();
        let disabled_group = create_element(&mut document, "optgroup", true);
        document.append_child(inner_select, disabled_group).unwrap();
        let enabled_nested_group = create_element(&mut document, "optgroup", false);
        document
            .append_child(disabled_group, enabled_nested_group)
            .unwrap();
        let nested_group_option = create_element(&mut document, "option", false);
        document
            .append_child(enabled_nested_group, nested_group_option)
            .unwrap();
        let disabled_group_option = create_element(&mut document, "option", false);
        document
            .append_child(disabled_group, disabled_group_option)
            .unwrap();

        let enabled = parse_selector(":enabled").unwrap();
        let disabled = parse_selector(":disabled").unwrap();
        let mut scratch = SelectorMatchScratch::default();
        for node_id in [
            inner_select,
            direct_option,
            enabled_nested_group,
            nested_group_option,
        ] {
            assert!(enabled.matches(&document, node_id, &mut scratch));
            assert!(!disabled.matches(&document, node_id, &mut scratch));
        }
        for node_id in [outer_select, disabled_group, disabled_group_option] {
            assert!(!enabled.matches(&document, node_id, &mut scratch));
            assert!(disabled.matches(&document, node_id, &mut scratch));
        }
    }

    #[test]
    fn target_selector_parser_preserves_specificity_and_negation() {
        for (source, specificity) in [
            (":target", super::Specificity(0, 1, 0)),
            ("section:TARGET", super::Specificity(0, 1, 1)),
            (".target:target:target", super::Specificity(0, 3, 0)),
            (":not(:target)", super::Specificity(0, 1, 0)),
        ] {
            assert_eq!(
                parse_selector(source).unwrap().specificity(),
                specificity,
                "{source}"
            );
        }
        assert!(parse_selector(":target()").is_none());
        assert!(parse_selector(":targeting").is_none());
    }

    #[test]
    fn language_selector_parser_preserves_specificity_and_rejects_invalid_arguments() {
        for (source, specificity) in [
            (":lang(en)", super::Specificity(0, 1, 0)),
            ("p:LANG( en-US )", super::Specificity(0, 1, 1)),
            (":lang(en):lang(fr)", super::Specificity(0, 2, 0)),
            (":not(:lang(en))", super::Specificity(0, 1, 0)),
        ] {
            assert_eq!(
                parse_selector(source).unwrap().specificity(),
                specificity,
                "{source}"
            );
        }
        assert_eq!(
            parse_selector(":lang(日本語)").unwrap().specificity(),
            super::Specificity(0, 1, 0)
        );
        assert_eq!(
            parse_selector(":lang(\u{00a0})").unwrap().specificity(),
            super::Specificity(0, 1, 0)
        );

        for source in [
            ":lang",
            ":lang()",
            ":lang('en')",
            ":lang(\"en\")",
            ":lang(2en)",
            ":lang(-)",
            ":lang(--en)",
            ":lang(en US)",
            ":lang(en,fr)",
            ":lang(en\\-US)",
            ":lang(\u{0080})",
            ":lang(en",
            ":lang(en))",
        ] {
            assert!(parse_selector(source).is_none(), "accepted {source:?}");
        }
    }

    #[test]
    fn negation_selector_matches_supported_simple_selectors_and_keeps_index_candidates() {
        let document = acro_html::parse(
            "<main><div id='first' class='card enabled' data-kind='report' data-label='a)b,c'>text</div><div id='second' class='card disabled' data-kind='draft'></div></main>",
        )
        .unwrap();
        let find = |id: &str| {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == id))
                })
                .unwrap()
        };
        let first = find("first");
        let second = find("second");
        let mut scratch = SelectorMatchScratch::default();
        let matches = |source: &str, node_id, scratch: &mut SelectorMatchScratch| {
            parse_selector(source)
                .unwrap()
                .matches(&document, node_id, scratch)
        };

        for source in [
            "div:not(.disabled)",
            "div:not( .disabled )",
            "div:not(#second)",
            "div:not([data-kind=draft])",
            "div:not(:empty)",
            "div:not(:last-child)",
            "div:not(:nth-child(2))",
            "div:not([data-label='missing'])",
            "div:not(span)",
            "main > div:not(.disabled)",
            "main:not(.disabled) > div",
        ] {
            assert!(
                matches(source, first, &mut scratch),
                "did not match {source:?}"
            );
        }
        for source in [
            "div:not(.enabled)",
            "div:not(#first)",
            "div:not([data-kind=report])",
            "div:not(:first-child)",
            "div:not(:nth-child(1))",
            "div:not([data-label='a)b,c'])",
            "div:not(div)",
            "div:not(*)",
        ] {
            assert!(!matches(source, first, &mut scratch), "matched {source:?}");
        }
        assert!(matches("div:not(.enabled)", second, &mut scratch));
        assert!(!matches("div:not(.disabled)", second, &mut scratch));
        assert!(matches("div:not(:nth-last-child(1))", first, &mut scratch));
        assert!(!matches("div:not(:nth-last-child(2))", first, &mut scratch));
        assert!(matches("div:not(:nth-last-child(2))", second, &mut scratch));
        assert!(!matches("div:not(:empty)", second, &mut scratch));
        assert!(matches(":not(.disabled)", first, &mut scratch));
        assert!(!matches(":not(.disabled)", second, &mut scratch));

        let mut source = String::from(":not(.disabled) { color: red; }");
        for index in 0..15 {
            source.push_str(&format!(".unused{index} {{ color: blue; }}"));
        }
        let rules = parse_stylesheet(&source, 0);
        let index = RuleIndex::new(&rules);
        let mut candidates = Vec::new();
        let element = match document.node(first).map(|node| node.kind()) {
            Some(NodeKind::Element(element)) => element,
            _ => unreachable!(),
        };
        assert!(index.candidate_rules(element, &mut candidates));
        assert!(candidates.contains(&0));
        assert_eq!(index.universal, [0]);
    }

    #[test]
    fn root_selector_matches_only_the_document_element_and_keeps_index_candidates() {
        let document =
            acro_html::parse("<html><body><div id='nested'></div></body></html>").unwrap();
        let find_tag = |tag: &str| {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case(tag))
                })
                .unwrap()
        };
        let root = find_tag("html");
        let body = find_tag("body");
        let nested = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "nested"))
            })
            .unwrap();
        let mut scratch = SelectorMatchScratch::default();
        let matches = |source: &str, node_id, scratch: &mut SelectorMatchScratch| {
            parse_selector(source)
                .unwrap()
                .matches(&document, node_id, scratch)
        };

        for source in [":root", "html:root", "*:root", ":root:root"] {
            assert!(
                matches(source, root, &mut scratch),
                "did not match {source:?}"
            );
        }
        for source in ["body:root", ":root:not(:root)"] {
            assert!(!matches(source, root, &mut scratch), "matched {source:?}");
        }
        for node_id in [body, nested] {
            assert!(!matches(":root", node_id, &mut scratch));
            assert!(matches(":not(:root)", node_id, &mut scratch));
        }
        assert!(!matches(":not(:root)", root, &mut scratch));
        assert!(scratch.ancestors.is_empty());
        assert!(scratch.previous_element_siblings.is_empty());
        assert!(scratch.last_element_children.is_empty());
        assert!(scratch.element_child_positions.is_empty());
        assert!(scratch.element_child_positions_from_end.is_empty());
        assert!(scratch.element_type_positions.is_empty());
        assert!(scratch.element_type_positions_from_end.is_empty());
        assert!(scratch.active_elements.is_empty());

        let mut source = String::from(":root { color: red; }");
        for index in 0..15 {
            source.push_str(&format!(".unused{index} {{ color: blue; }}"));
        }
        let rules = parse_stylesheet(&source, 0);
        let index = RuleIndex::new(&rules);
        let root_element = match document.node(root).map(|node| node.kind()) {
            Some(NodeKind::Element(element)) => element,
            _ => unreachable!(),
        };
        let mut candidates = Vec::new();
        assert!(index.candidate_rules(root_element, &mut candidates));
        assert!(candidates.contains(&0));
        assert_eq!(index.universal, [0]);

        let tagged_rules = parse_stylesheet("html:root { color: red; }", 0);
        let tagged_index = RuleIndex::new(&tagged_rules);
        assert_eq!(tagged_index.by_tag.get("html").unwrap(), &[0]);
    }

    #[test]
    fn active_selector_without_target_does_not_allocate_ancestor_bits() {
        let document = acro_html::parse(
            "<style>.target:active { color: red; }</style><span class='target'></span>",
        )
        .unwrap();
        let target = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "class" && &*attribute.value == "target"))
            })
            .unwrap();
        let selector = parse_selector(".target:active").unwrap();
        let mut scratch = SelectorMatchScratch::default();

        scratch.set_interaction_targets(&document, crate::StyleInteractionState::default());
        assert!(!selector.matches(&document, target, &mut scratch));
        assert!(scratch.active_elements.is_empty());
    }

    #[test]
    fn focus_within_ancestor_bits_are_lazy_until_the_pseudo_is_matched() {
        let document =
            acro_html::parse("<main id='ancestor'><span class='target'></span></main>").unwrap();
        let target = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "class" && &*attribute.value == "target"))
            })
            .unwrap();
        let ancestor = document
            .node_ids()
            .find(|node_id| {
                matches!(document.node(*node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "ancestor"))
            })
            .unwrap();
        let focused = parse_selector(".target:focus").unwrap();
        let focus_within = parse_selector("main:focus-within").unwrap();
        let mut scratch = SelectorMatchScratch::default();
        scratch.set_interaction_targets(&document, crate::StyleInteractionState::default());
        assert!(!focus_within.matches(&document, ancestor, &mut scratch));
        assert!(scratch.focus_within_elements.is_empty());

        scratch.set_interaction_targets(
            &document,
            crate::StyleInteractionState {
                focus_target: Some(target),
                ..crate::StyleInteractionState::default()
            },
        );

        assert!(focused.matches(&document, target, &mut scratch));
        assert!(scratch.focus_within_elements.is_empty());
        assert!(focus_within.matches(&document, ancestor, &mut scratch));
        assert_eq!(
            scratch.focus_within_elements.len(),
            document.len().div_ceil(super::HOVERED_NODE_BITS)
        );
    }

    #[test]
    fn root_selector_matches_only_the_first_document_element_child() {
        let mut document = Document::new();
        let text = document.create_text("leading text").unwrap();
        let first = document.create_element("first", Vec::new()).unwrap();
        let second = document.create_element("second", Vec::new()).unwrap();
        document.append_child(document.root(), text).unwrap();
        document.append_child(document.root(), first).unwrap();
        document.append_child(document.root(), second).unwrap();
        let root_selector = parse_selector(":root").unwrap();
        let not_root_selector = parse_selector(":not(:root)").unwrap();
        let root_only_of_type = parse_selector("first:only-of-type").unwrap();
        let mut scratch = SelectorMatchScratch::default();

        assert!(root_selector.matches(&document, first, &mut scratch));
        assert!(root_only_of_type.matches(&document, first, &mut scratch));
        assert!(!root_selector.matches(&document, second, &mut scratch));
        assert!(!not_root_selector.matches(&document, first, &mut scratch));
        assert!(not_root_selector.matches(&document, second, &mut scratch));
    }

    #[test]
    fn only_child_requires_an_element_parent_and_ignores_non_element_siblings() {
        let document = acro_html::parse(
            "<section id='single'>before<span id='only'>content</span>after</section><section id='multiple'><span id='first'></span><em id='second'></em></section>",
        )
        .unwrap();
        let find = |id: &str| {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == id))
                })
                .unwrap()
        };
        let only = find("only");
        let first = find("first");
        let second = find("second");
        let html = document
            .children(document.root())
            .find(|&node_id| {
                matches!(document.node(node_id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("html"))
            })
            .unwrap();
        let mut scratch = SelectorMatchScratch::default();
        let matches = |source: &str, node_id, scratch: &mut SelectorMatchScratch| {
            parse_selector(source)
                .unwrap()
                .matches(&document, node_id, scratch)
        };

        assert!(matches("span:only-child", only, &mut scratch));
        assert!(matches("section > #only:only-child", only, &mut scratch));
        assert!(!matches("span:only-child", first, &mut scratch));
        assert!(!matches("em:only-child", second, &mut scratch));
        assert!(matches("span:not(:only-child)", first, &mut scratch));
        assert!(!matches("span:not(:only-child)", only, &mut scratch));
        assert!(!matches("html:only-child", html, &mut scratch));
        assert!(matches("html:not(:only-child)", html, &mut scratch));

        let mut source = String::from(":only-child { color: red; }");
        for index in 0..15 {
            source.push_str(&format!(".unused{index} {{ color: blue; }}"));
        }
        let rules = parse_stylesheet(&source, 0);
        let index = RuleIndex::new(&rules);
        let mut candidates = Vec::new();
        let element = match document.node(only).map(|node| node.kind()) {
            Some(NodeKind::Element(element)) => element,
            _ => unreachable!(),
        };
        assert!(index.candidate_rules(element, &mut candidates));
        assert!(candidates.contains(&0));
        assert_eq!(index.universal, [0]);
    }

    #[test]
    fn attribute_selectors_match_presence_operators_and_ascii_case_flags() {
        let mut document = Document::new();
        let parent = document
            .create_element("div", vec![acro_dom::Attribute::new("data-parent", "yes")])
            .unwrap();
        document.append_child(document.root(), parent).unwrap();
        let element = document
            .create_element(
                "button",
                vec![
                    acro_dom::Attribute::new("data-empty", ""),
                    acro_dom::Attribute::new("data-label", "Mixed Card"),
                    acro_dom::Attribute::new("data-file", "img/thumb/photo.png"),
                    acro_dom::Attribute::new("data-role", "secondary\tprimary\x0ccompact"),
                    acro_dom::Attribute::new("lang", "en-US"),
                    acro_dom::Attribute::new("data-unicode", "ÄBC"),
                ],
            )
            .unwrap();
        document.append_child(parent, element).unwrap();
        let mut scratch = SelectorMatchScratch::default();
        let matches = |source: &str, scratch: &mut SelectorMatchScratch| {
            parse_selector(source)
                .unwrap()
                .matches(&document, element, scratch)
        };

        for source in [
            "[DATA-EMPTY]",
            "div[data-parent=yes] > button[data-empty]",
            "[data-empty=\"\"]",
            "[data-role~=primary]",
            "[data-role~=compact]",
            "[data-role~=PRIMARY i]",
            "[lang|=en]",
            "[ lang \t |= \n en ]",
            "[lang|=EN i]",
            "[data-file^=\"img/\"]",
            "[data-file^=\"IMG/\" i]",
            "[data-file$=\".png\"]",
            "[data-file$=\".PNG\" i]",
            "[data-file*=thumb]",
            "[data-file*=THUMB i]",
            "[data-unicode=\"ÄBC\" s]",
            "[data-label=\"mixed card\" i]",
            "[data-label=\"Mixed Card\" s]",
        ] {
            assert!(matches(source, &mut scratch), "did not match {source:?}");
        }
        for source in [
            "[missing]",
            "[data-role~=missing]",
            "[lang|=e]",
            "[data-file^=photo]",
            "[data-file$=img]",
            "[data-file*=missing]",
            "[data-label=\"mixed card\"]",
            "[data-label=\"mixed card\" s]",
            "[data-empty^=\"\"]",
            "[data-empty$=\"\"]",
            "[data-empty*=\"\"]",
            "[data-empty~=\"\"]",
            "[data-unicode=\"äbc\" i]",
        ] {
            assert!(!matches(source, &mut scratch), "matched {source:?}");
        }
    }

    #[test]
    fn stylesheet_attribute_strings_keep_commas_braces_and_comment_markers() {
        let rules = parse_stylesheet(r#"[data-label="a,b}/*c*/d"], #target { color: red; }"#, 0);
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].selectors.len(), 2);

        let mut document = Document::new();
        let element = document
            .create_element(
                "div",
                vec![acro_dom::Attribute::new("data-label", "a,b}/*c*/d")],
            )
            .unwrap();
        document.append_child(document.root(), element).unwrap();
        let mut scratch = SelectorMatchScratch::default();
        assert!(rules[0].selectors[0].matches(&document, element, &mut scratch));
    }

    #[test]
    fn empty_pseudo_ignores_empty_text_but_rejects_nonempty_content() {
        let mut document = Document::new();
        let empty = document.create_element("div", Vec::new()).unwrap();
        document.append_child(document.root(), empty).unwrap();
        let empty_text = document.create_element("div", Vec::new()).unwrap();
        document.append_child(document.root(), empty_text).unwrap();
        let empty_text_node = document.create_text("").unwrap();
        document.append_child(empty_text, empty_text_node).unwrap();
        let whitespace_text = document.create_element("div", Vec::new()).unwrap();
        document
            .append_child(document.root(), whitespace_text)
            .unwrap();
        let whitespace = document.create_text(" ").unwrap();
        document.append_child(whitespace_text, whitespace).unwrap();
        let element_child = document.create_element("div", Vec::new()).unwrap();
        document
            .append_child(document.root(), element_child)
            .unwrap();
        let nested_element = document.create_element("span", Vec::new()).unwrap();
        document
            .append_child(element_child, nested_element)
            .unwrap();

        let selector = parse_selector("div:empty").unwrap();
        let mut scratch = SelectorMatchScratch::default();
        assert!(selector.matches(&document, empty, &mut scratch));
        assert!(selector.matches(&document, empty_text, &mut scratch));
        assert!(!selector.matches(&document, whitespace_text, &mut scratch));
        assert!(!selector.matches(&document, element_child, &mut scratch));
    }

    #[test]
    fn parses_nth_child_integer_and_an_plus_b_forms() {
        let cases = [
            ("1", NthChild { a: 0, b: 1 }),
            ("0n + 5", NthChild { a: 0, b: 5 }),
            ("n", NthChild { a: 1, b: 0 }),
            ("+N", NthChild { a: 1, b: 0 }),
            ("-n+6", NthChild { a: -1, b: 6 }),
            ("3n - 2", NthChild { a: 3, b: -2 }),
            ("odd", NthChild { a: 2, b: 1 }),
            ("EVEN", NthChild { a: 2, b: 0 }),
            ("+6", NthChild { a: 0, b: 6 }),
            ("-9223372036854775808n", NthChild { a: i64::MIN, b: 0 }),
        ];

        for (argument, expected) in cases {
            let selector = parse_selector(&format!(".item:nth-child({argument})")).unwrap();
            assert_eq!(selector.compounds[0].nth_children, [expected], "{argument}");
            assert_eq!(selector.specificity(), super::Specificity(0, 2, 0));

            let selector = parse_selector(&format!(".item:nth-last-child({argument})")).unwrap();
            assert_eq!(
                selector.compounds[0].nth_last_children,
                [expected],
                "{argument}"
            );
            assert_eq!(selector.specificity(), super::Specificity(0, 2, 0));
        }

        let chain = parse_selector(
            "main .card:NTH-CHILD(+3n - 2) > span#focus:nth-child(odd):nth-child(4)",
        )
        .unwrap();
        assert_eq!(
            chain.combinators,
            [Combinator::Descendant, Combinator::Child]
        );
        assert_eq!(chain.compounds[1].nth_children, [NthChild { a: 3, b: -2 }]);
        assert_eq!(
            chain.compounds[2].nth_children,
            [NthChild { a: 2, b: 1 }, NthChild { a: 0, b: 4 }]
        );
        assert_eq!(chain.specificity(), super::Specificity(1, 4, 2));

        let chain = parse_selector(
            "main .card:NTH-LAST-CHILD(+3n - 2) > span#focus:nth-last-child(odd):nth-last-child(4)",
        )
        .unwrap();
        assert_eq!(
            chain.combinators,
            [Combinator::Descendant, Combinator::Child]
        );
        assert_eq!(
            chain.compounds[1].nth_last_children,
            [NthChild { a: 3, b: -2 }]
        );
        assert_eq!(
            chain.compounds[2].nth_last_children,
            [NthChild { a: 2, b: 1 }, NthChild { a: 0, b: 4 }]
        );
        assert_eq!(chain.specificity(), super::Specificity(1, 4, 2));

        let nth_last = parse_selector("main .card:NTH-LAST-CHILD(+3n - 2) > span#focus").unwrap();
        assert_eq!(
            nth_last.compounds[1].nth_last_children,
            [NthChild { a: 3, b: -2 }]
        );
        assert_eq!(nth_last.specificity(), super::Specificity(1, 2, 2));
    }

    #[test]
    fn of_type_selector_parser_preserves_specificity_and_rejects_invalid_arguments() {
        for (source, expected) in [
            (":first-of-type", super::Specificity(0, 1, 0)),
            ("p:last-of-type", super::Specificity(0, 1, 1)),
            ("span:only-of-type", super::Specificity(0, 1, 1)),
            ("p:nth-of-type(2n + 1)", super::Specificity(0, 1, 1)),
            ("P:nth-last-of-type(odd)", super::Specificity(0, 1, 1)),
            (
                "p:nth-of-type(2):nth-last-of-type(1)",
                super::Specificity(0, 2, 1),
            ),
            (":not(:first-of-type)", super::Specificity(0, 1, 0)),
            (":not(:nth-of-type(2))", super::Specificity(0, 1, 0)),
        ] {
            assert_eq!(
                parse_selector(source).unwrap().specificity(),
                expected,
                "{source}"
            );
        }

        for source in [
            ":first-of-type()",
            ":last-of-type(1)",
            ":only-of-typeing",
            ":nth-of-type",
            ":nth-of-type()",
            ":nth-of-type(1n +)",
            ":nth-last-of-type(9223372036854775808)",
            ":not(:only-of-type())",
        ] {
            assert!(parse_selector(source).is_none(), "accepted {source:?}");
        }
    }

    #[test]
    fn of_type_selectors_count_same_tag_siblings_in_document_order() {
        let mut document = Document::new();
        let parent = document.create_element("section", Vec::new()).unwrap();
        document.append_child(document.root(), parent).unwrap();
        let first_paragraph = document.create_element("P", Vec::new()).unwrap();
        let text = document.create_text("between").unwrap();
        let span = document.create_element("span", Vec::new()).unwrap();
        let second_paragraph = document.create_element("p", Vec::new()).unwrap();
        let italic = document.create_element("i", Vec::new()).unwrap();
        let third_paragraph = document.create_element("p", Vec::new()).unwrap();
        for child in [
            first_paragraph,
            text,
            span,
            second_paragraph,
            italic,
            third_paragraph,
        ] {
            document.append_child(parent, child).unwrap();
        }

        let mut scratch = SelectorMatchScratch::default();
        let matches = |source: &str, node_id, scratch: &mut SelectorMatchScratch| {
            parse_selector(source)
                .unwrap()
                .matches(&document, node_id, scratch)
        };

        assert!(matches("p:first-of-type", first_paragraph, &mut scratch));
        assert!(!matches("p:first-of-type", second_paragraph, &mut scratch));
        assert!(matches("p:last-of-type", third_paragraph, &mut scratch));
        assert!(!matches("p:last-of-type", second_paragraph, &mut scratch));
        assert!(matches(
            "P:nth-of-type(even)",
            second_paragraph,
            &mut scratch
        ));
        assert!(matches(
            "p:nth-last-of-type(1)",
            third_paragraph,
            &mut scratch
        ));
        assert!(matches("span:only-of-type", span, &mut scratch));
        assert!(matches("i:only-of-type", italic, &mut scratch));
        assert!(!matches("p:only-of-type", first_paragraph, &mut scratch));
        assert!(matches(
            "p:not(:nth-of-type(2))",
            third_paragraph,
            &mut scratch
        ));
        assert!(!matches(
            "p:not(:nth-of-type(2))",
            second_paragraph,
            &mut scratch
        ));

        assert_eq!(scratch.element_type_positions[first_paragraph.index()], 1);
        assert_eq!(scratch.element_type_positions[second_paragraph.index()], 2);
        assert_eq!(
            scratch.element_type_positions_from_end[second_paragraph.index()],
            2
        );
        assert_eq!(
            scratch.element_type_positions_from_end[third_paragraph.index()],
            1
        );
    }

    #[test]
    fn nth_child_formula_matches_positive_one_based_positions() {
        let positions = 1_u16..=8;
        let cases = [
            (NthChild { a: 2, b: 1 }, vec![1, 3, 5, 7]),
            (NthChild { a: 2, b: 0 }, vec![2, 4, 6, 8]),
            (NthChild { a: 0, b: 5 }, vec![5]),
            (NthChild { a: 3, b: -2 }, vec![1, 4, 7]),
            (NthChild { a: -1, b: 6 }, vec![1, 2, 3, 4, 5, 6]),
            (NthChild { a: 0, b: 0 }, vec![]),
            (NthChild { a: -2, b: 7 }, vec![1, 3, 5, 7]),
        ];

        for (formula, expected) in cases {
            let actual = positions
                .clone()
                .filter(|&position| formula.matches_position(position))
                .collect::<Vec<_>>();
            assert_eq!(actual, expected, "{formula:?}");
        }
    }

    #[test]
    fn child_position_pseudos_match_the_root_and_element_siblings() {
        let mut document = Document::new();
        let root = document.create_element("html", Vec::new()).unwrap();
        document.append_child(document.root(), root).unwrap();
        let parent = document.create_element("div", Vec::new()).unwrap();
        document.append_child(root, parent).unwrap();
        let child = document.create_element("span", Vec::new()).unwrap();
        document.append_child(parent, child).unwrap();
        let last_child = document.create_element("em", Vec::new()).unwrap();
        document.append_child(parent, last_child).unwrap();

        let root_selector = parse_selector("html:first-child").unwrap();
        let root_last_selector = parse_selector("html:last-child").unwrap();
        let root_nth_selector = parse_selector("html:nth-child(1)").unwrap();
        let root_nth_last_selector = parse_selector("html:nth-last-child(1)").unwrap();
        let second_nth_selector = parse_selector("em:nth-child(2)").unwrap();
        let never_nth_selector = parse_selector("em:nth-child(0n)").unwrap();
        let first_from_end_nth_selector = parse_selector("em:nth-last-child(1)").unwrap();
        let second_from_end_nth_selector = parse_selector("span:nth-last-child(2)").unwrap();
        let never_nth_last_selector = parse_selector("em:nth-last-child(0n)").unwrap();
        let child_selector = parse_selector("span:first-child").unwrap();
        let non_last_selector = parse_selector("span:last-child").unwrap();
        let last_selector = parse_selector("em:last-child").unwrap();
        let mut scratch = SelectorMatchScratch::default();

        assert!(root_selector.matches(&document, root, &mut scratch));
        assert!(root_last_selector.matches(&document, root, &mut scratch));
        assert!(root_nth_selector.matches(&document, root, &mut scratch));
        assert!(root_nth_last_selector.matches(&document, root, &mut scratch));
        assert!(child_selector.matches(&document, child, &mut scratch));
        assert!(!non_last_selector.matches(&document, child, &mut scratch));
        assert!(last_selector.matches(&document, last_child, &mut scratch));
        assert!(second_nth_selector.matches(&document, last_child, &mut scratch));
        assert!(!never_nth_selector.matches(&document, last_child, &mut scratch));
        assert!(first_from_end_nth_selector.matches(&document, last_child, &mut scratch));
        assert!(second_from_end_nth_selector.matches(&document, child, &mut scratch));
        assert!(!never_nth_last_selector.matches(&document, last_child, &mut scratch));
        assert_eq!(scratch.element_child_positions.len(), document.len());
        assert_eq!(
            scratch.element_child_positions_from_end.len(),
            document.len()
        );
    }

    #[test]
    fn rule_index_covers_matching_selector_lists_with_one_entry_per_selector() {
        let document = acro_html::parse(
            "<style>* { color: red; } div.a.b { color: blue; } #chosen.a { color: green; } .other, .b { color: black; } span.a { color: navy; }</style><div id='chosen' class='a b'></div>",
        )
        .unwrap();
        let element = document
            .node_ids()
            .find_map(|id| match document.node(id).map(|node| node.kind()) {
                Some(acro_dom::NodeKind::Element(element)) if &*element.tag_name == "div" => {
                    Some(element)
                }
                _ => None,
            })
            .unwrap();
        let rules = parse_stylesheet(
            "* { color: red; } div.a.b { color: blue; } #chosen.a { color: green; } .other, .b { color: black; } span.a { color: navy; } .unused0 { color: red; } .unused1 { color: red; } .unused2 { color: red; } .unused3 { color: red; } .unused4 { color: red; } .unused5 { color: red; } .unused6 { color: red; } .unused7 { color: red; } .unused8 { color: red; } .unused9 { color: red; } .unused10 { color: red; } .unused11 { color: red; } .unused12 { color: red; } .unused13 { color: red; } .unused14 { color: red; } .unused15 { color: red; }",
            0,
        );
        let index = RuleIndex::new(&rules);
        let mut candidates = Vec::new();
        assert!(index.candidate_rules(element, &mut candidates));

        let expected = rules
            .iter()
            .enumerate()
            .filter_map(|(index, rule)| {
                rule.selectors
                    .iter()
                    .any(|selector| selector.matches_rightmost(element))
                    .then_some(index)
            })
            .collect::<Vec<_>>();
        let matched = candidates
            .iter()
            .copied()
            .filter(|index| {
                rules[*index]
                    .selectors
                    .iter()
                    .any(|selector| selector.matches_rightmost(element))
            })
            .collect::<Vec<_>>();
        let indexed_selector_count = index.universal.len()
            + index.by_id.values().map(Vec::len).sum::<usize>()
            + index.by_class.values().map(Vec::len).sum::<usize>()
            + index.by_tag.values().map(Vec::len).sum::<usize>();

        assert_eq!(matched, expected);
        assert_eq!(&expected, &[0, 1, 2, 3]);
        assert_eq!(&candidates[..5], &[0, 1, 2, 3, 4]);
        assert_eq!(
            indexed_selector_count,
            rules.iter().map(|rule| rule.selectors.len()).sum::<usize>()
        );
    }

    #[test]
    fn rule_index_deduplicates_overlapping_selector_list_candidates_before_fallback() {
        let mut source = String::new();
        for rule in 0..200 {
            source.push_str(&format!(
                "#winner, .a{rule}, .b{rule}, div {{ color: red; }}"
            ));
        }
        for rule in 0..312 {
            source.push_str(&format!(".unused{rule} {{ color: blue; }}"));
        }
        let rules = parse_stylesheet(&source, 0);
        let classes = (0..200)
            .flat_map(|rule| [format!("a{rule}"), format!("b{rule}")])
            .collect::<Vec<_>>()
            .join(" ");
        let element = acro_dom::ElementData {
            tag_name: "div".into(),
            attributes: vec![
                acro_dom::Attribute::new("id", "winner"),
                acro_dom::Attribute::new("class", classes),
            ],
        };
        let index = RuleIndex::new(&rules);
        let mut candidates = Vec::new();

        assert!(index.is_selective());
        assert!(index.candidate_rules(&element, &mut candidates));
        assert_eq!(candidates, (0..200).collect::<Vec<_>>());
        assert!(candidates.iter().all(|&rule_index| {
            rules[rule_index]
                .selectors
                .iter()
                .any(|selector| selector.matches_rightmost(&element))
        }));
    }

    #[test]
    fn rule_index_falls_back_to_a_scan_for_dense_universal_rules() {
        let rules = parse_stylesheet(
            "* { color: red; } * { color: blue; } * { color: green; } .target { color: black; }",
            0,
        );
        let document = acro_html::parse("<div class='target'></div>").unwrap();
        let element = document
            .node_ids()
            .find_map(|id| match document.node(id).map(|node| node.kind()) {
                Some(acro_dom::NodeKind::Element(element)) if &*element.tag_name == "div" => {
                    Some(element)
                }
                _ => None,
            })
            .unwrap();
        let index = RuleIndex::new(&rules);
        assert!(!index.is_selective());
        let mut candidates = Vec::new();

        assert!(!index.candidate_rules(element, &mut candidates));
        assert!(candidates.is_empty());
    }

    #[test]
    fn rule_index_keeps_case_insensitive_tag_matching_for_dom_elements() {
        let rules = parse_stylesheet(
            "div { color: red; } span { color: blue; } p { color: green; } section { color: black; } article { color: navy; } main { color: gray; } footer { color: silver; }",
            0,
        );
        let index = RuleIndex::new(&rules);
        let element = acro_dom::ElementData {
            tag_name: "DIV".into(),
            attributes: Vec::new(),
        };
        let mut candidates = Vec::new();

        assert!(index.candidate_rules(&element, &mut candidates));
        assert_eq!(candidates, [0]);
    }

    #[test]
    fn rule_index_skips_a_single_dense_tag_bucket() {
        let rules = parse_stylesheet(
            "div { color: red; } div { color: blue; } div { color: green; } div { color: black; }",
            0,
        );

        assert!(!RuleIndex::new(&rules).is_selective());
    }
}
