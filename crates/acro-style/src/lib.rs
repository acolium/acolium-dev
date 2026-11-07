#![forbid(unsafe_code)]
//! Computed style storage and the initial user-agent style rules.

mod css;
mod media;

use std::{collections::HashMap, fmt};

use acro_dom::{Document, NodeKind};
use acro_foundation::{Cursor, NodeId};

pub use media::MAX_LINK_MEDIA_QUERY_BYTES;

// Measurements show roughly millisecond scans above this product; small stylesheets stay linear.
const MIN_AUTHOR_SELECTOR_CHECKS_FOR_INDEX: usize = 65_536;
pub const MAX_LINKED_STYLESHEET_SOURCES: usize = 32;
pub const MAX_LINKED_STYLESHEET_SOURCE_BYTES: usize = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkedStylesheetSource<'a> {
    pub link_node: NodeId,
    pub source: &'a str,
}

/// CSS-pixel dimensions used for viewport media features and viewport-relative lengths.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MediaViewport {
    pub width_px: f32,
    pub height_px: f32,
}

impl MediaViewport {
    #[must_use]
    pub const fn new(width_px: f32, height_px: f32) -> Self {
        Self {
            width_px,
            height_px,
        }
    }
}

/// Current pointer, keyboard, press, and URL-fragment targets for one style computation.
/// Hover and active state also apply to the target's element ancestors; focus, focus-visible, and
/// target state do not. `focus_visible_target` must be the focused element when the user agent's
/// focus-indication heuristic says to show an indicator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StyleInteractionState {
    pub hover_target: Option<NodeId>,
    pub focus_target: Option<NodeId>,
    pub focus_visible_target: Option<NodeId>,
    pub active_target: Option<NodeId>,
    pub target_target: Option<NodeId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkedStylesheetError {
    TooManySources,
    SourceBytesExceeded,
    InvalidLinkNode,
    DisabledLinkNode,
    AlternateStylesheetNode,
    UnsupportedType,
    DuplicateLinkNode,
}

impl fmt::Display for LinkedStylesheetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::TooManySources => "linked stylesheet source count exceeds the supported limit",
            Self::SourceBytesExceeded => {
                "linked stylesheet source bytes exceed the supported limit"
            }
            Self::InvalidLinkNode => {
                "linked stylesheet source does not identify a head stylesheet link"
            }
            Self::DisabledLinkNode => "linked stylesheet source identifies a disabled link",
            Self::AlternateStylesheetNode => {
                "linked stylesheet source identifies an unselected alternate stylesheet"
            }
            Self::UnsupportedType => "linked stylesheet source identifies an unsupported type hint",
            Self::DuplicateLinkNode => "linked stylesheet source repeats a link node",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for LinkedStylesheetError {}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, 255)
    }

    #[must_use]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CaretColor {
    #[default]
    Auto,
    CurrentColor,
    Specified(Color),
}

impl CaretColor {
    #[must_use]
    pub const fn used_color(self, current_color: Color) -> Color {
        match self {
            Self::Auto | Self::CurrentColor => current_color,
            Self::Specified(color) => color,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum BorderStyle {
    #[default]
    None,
    Hidden,
    Solid,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Border {
    /// Top, right, bottom, and left widths in CSS pixels.
    pub widths: [f32; 4],
    /// Top, right, bottom, and left computed colors.
    pub colors: [Color; 4],
    /// Top, right, bottom, and left line styles.
    pub styles: [BorderStyle; 4],
    color_is_current: [bool; 4],
}

impl fmt::Debug for Border {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Border")
            .field("widths", &self.widths)
            .field("colors", &self.colors)
            .field("styles", &self.styles)
            .finish()
    }
}

impl Default for Border {
    fn default() -> Self {
        Self {
            widths: [3.0; 4],
            colors: [Color::BLACK; 4],
            styles: [BorderStyle::None; 4],
            color_is_current: [true; 4],
        }
    }
}

impl Border {
    #[must_use]
    pub const fn used_widths(self) -> [f32; 4] {
        [
            if matches!(self.styles[0], BorderStyle::Solid) {
                self.widths[0]
            } else {
                0.0
            },
            if matches!(self.styles[1], BorderStyle::Solid) {
                self.widths[1]
            } else {
                0.0
            },
            if matches!(self.styles[2], BorderStyle::Solid) {
                self.widths[2]
            } else {
                0.0
            },
            if matches!(self.styles[3], BorderStyle::Solid) {
                self.widths[3]
            } else {
                0.0
            },
        ]
    }

    #[must_use]
    pub const fn solid_sides(self) -> [bool; 4] {
        [
            matches!(self.styles[0], BorderStyle::Solid),
            matches!(self.styles[1], BorderStyle::Solid),
            matches!(self.styles[2], BorderStyle::Solid),
            matches!(self.styles[3], BorderStyle::Solid),
        ]
    }

    fn set_colors(&mut self, colors: [Option<Color>; 4]) {
        for (index, color) in colors.into_iter().enumerate() {
            self.set_color(index, color);
        }
    }

    fn inherit_all(&mut self, parent: Option<Self>) {
        if let Some(parent) = parent {
            self.widths = parent.widths;
            self.styles = parent.styles;
            self.set_colors(parent.colors.map(Some));
        } else {
            *self = Self::default();
        }
    }

    fn inherit_side(&mut self, side: usize, parent: Option<Self>) {
        if let Some(parent) = parent {
            self.widths[side] = parent.widths[side];
            self.styles[side] = parent.styles[side];
            self.set_color(side, Some(parent.colors[side]));
        } else {
            self.widths[side] = 3.0;
            self.styles[side] = BorderStyle::None;
            self.set_color(side, None);
        }
    }

    fn set_color(&mut self, index: usize, color: Option<Color>) {
        if let Some(color) = color {
            self.colors[index] = color;
            self.color_is_current[index] = false;
        } else {
            self.color_is_current[index] = true;
        }
    }

    fn resolve_current_color(&mut self, current_color: Color) {
        for index in 0..self.colors.len() {
            if self.color_is_current[index] {
                self.colors[index] = current_color;
                self.color_is_current[index] = false;
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum OutlineStyle {
    #[default]
    None,
    Solid,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum TextDecorationStyle {
    #[default]
    Solid,
    Double,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u8)]
pub enum TextDecorationLine {
    #[default]
    None = 0,
    Underline = 0b001,
    Overline = 0b010,
    LineThrough = 0b100,
    UnderlineOverline = 0b011,
    UnderlineLineThrough = 0b101,
    OverlineLineThrough = 0b110,
    UnderlineOverlineLineThrough = 0b111,
}

impl TextDecorationLine {
    pub const fn contains(self, line: Self) -> bool {
        line as u8 != 0 && (self as u8 & line as u8) == line as u8
    }

    pub const fn line_count(self) -> usize {
        (self as u8 & Self::Underline as u8 != 0) as usize
            + (self as u8 & Self::Overline as u8 != 0) as usize
            + (self as u8 & Self::LineThrough as u8 != 0) as usize
    }

    pub const fn from_bits(bits: u8) -> Option<Self> {
        match bits {
            0 => Some(Self::None),
            0b001 => Some(Self::Underline),
            0b010 => Some(Self::Overline),
            0b011 => Some(Self::UnderlineOverline),
            0b100 => Some(Self::LineThrough),
            0b101 => Some(Self::UnderlineLineThrough),
            0b110 => Some(Self::OverlineLineThrough),
            0b111 => Some(Self::UnderlineOverlineLineThrough),
            _ => None,
        }
    }
}

pub const MAX_OUTLINE_WIDTH_PX: f32 = 4_096.0;
pub const MAX_OUTLINE_OFFSET_PX: f32 = 4_096.0;
pub const MAX_WORD_SPACING_PX: f32 = 4_096.0;
pub const MAX_LETTER_SPACING_PX: f32 = 4_096.0;

#[derive(Clone, Copy, PartialEq)]
pub struct Outline {
    pub width: f32,
    pub offset: f32,
    pub color: Color,
    pub style: OutlineStyle,
    color_is_current: bool,
}

impl fmt::Debug for Outline {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Outline")
            .field("width", &self.width)
            .field("offset", &self.offset)
            .field("color", &self.color)
            .field("style", &self.style)
            .finish()
    }
}

impl Default for Outline {
    fn default() -> Self {
        Self {
            width: 3.0,
            offset: 0.0,
            color: Color::BLACK,
            style: OutlineStyle::None,
            color_is_current: true,
        }
    }
}

impl Outline {
    fn set_color(&mut self, color: Option<Color>) {
        if let Some(color) = color {
            self.color = color;
            self.color_is_current = false;
        } else {
            self.color_is_current = true;
        }
    }

    fn resolve_current_color(&mut self, current_color: Color) {
        if self.color_is_current {
            self.color = current_color;
        }
    }

    #[must_use]
    pub const fn used_width(self) -> f32 {
        if matches!(self.style, OutlineStyle::Solid) {
            self.width
        } else {
            0.0
        }
    }

    #[must_use]
    pub fn is_painted(self) -> bool {
        matches!(self.style, OutlineStyle::Solid)
            && self.width.is_finite()
            && self.width > 0.0
            && self.width <= MAX_OUTLINE_WIDTH_PX
            && self.color.a > 0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Display {
    None,
    #[default]
    Inline,
    Block,
    Flex,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlexWrap {
    #[default]
    NoWrap,
    Wrap,
    WrapReverse,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlexDirection {
    #[default]
    Row,
    RowReverse,
    Column,
    ColumnReverse,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum FlexBasis {
    #[default]
    Auto,
    Length(f32),
    Percentage(f32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Visibility {
    #[default]
    Visible,
    Hidden,
}

/// Bounded HTML pointer-target policy from CSS Basic UI Level 4.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerEvents {
    #[default]
    Auto,
    None,
}

/// Bounded text-selection policy from CSS Basic User Interface Level 4.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UserSelect {
    #[default]
    Auto,
    Text,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overflow {
    #[default]
    Visible,
    Hidden,
    Clip,
    Auto,
    Scroll,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverscrollBehavior {
    #[default]
    Auto,
    Contain,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OverscrollBehaviorAxes {
    pub x: OverscrollBehavior,
    pub y: OverscrollBehavior,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OverscrollBehaviorValue {
    Value(OverscrollBehavior),
    Inherit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollbarWidth {
    #[default]
    Auto,
    Thin,
    None,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScrollbarColor {
    #[default]
    Auto,
    Explicit {
        thumb: Color,
        track: Color,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScrollbarWidthValue {
    Value(ScrollbarWidth),
    Inherit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScrollbarColorValue {
    Auto,
    Inherit,
    Explicit {
        thumb: Option<Color>,
        track: Option<Color>,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScrollbarStyle {
    pub width: ScrollbarWidth,
    pub color: ScrollbarColor,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum JustifyContent {
    #[default]
    Normal,
    FlexStart,
    Start,
    Center,
    FlexEnd,
    End,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
    SafeCenter,
    SafeStart,
    SafeEnd,
    SafeFlexStart,
    SafeFlexEnd,
    SafeLeft,
    SafeRight,
    UnsafeCenter,
    UnsafeStart,
    UnsafeEnd,
    UnsafeFlexStart,
    UnsafeFlexEnd,
    UnsafeLeft,
    UnsafeRight,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlignItems {
    FlexStart,
    Start,
    Center,
    FlexEnd,
    End,
    #[default]
    Stretch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlignSelf {
    #[default]
    Auto,
    FlexStart,
    Start,
    Center,
    FlexEnd,
    End,
    Stretch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlignContent {
    FlexStart,
    FlexEnd,
    Center,
    SpaceBetween,
    SpaceAround,
    #[default]
    Stretch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoxSizing {
    #[default]
    ContentBox,
    BorderBox,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ObjectFit {
    #[default]
    Fill,
    Contain,
    Cover,
    None,
    ScaleDown,
}

#[derive(Clone, Copy, PartialEq)]
pub struct ObjectPosition {
    horizontal_value: f32,
    vertical_value: f32,
    flags: u8,
}

impl ObjectPosition {
    const HORIZONTAL_LENGTH: u8 = 1;
    const VERTICAL_LENGTH: u8 = 1 << 1;
    const HORIZONTAL_FROM_FAR_EDGE: u8 = 1 << 2;
    const VERTICAL_FROM_FAR_EDGE: u8 = 1 << 3;

    pub const CENTER: Self = Self {
        horizontal_value: 50.0,
        vertical_value: 50.0,
        flags: 0,
    };

    #[must_use]
    pub const fn new(horizontal_percent: f32, vertical_percent: f32) -> Self {
        Self::from_components(
            LengthPercentage::Percentage(horizontal_percent),
            LengthPercentage::Percentage(vertical_percent),
        )
    }

    #[must_use]
    pub const fn from_components(horizontal: LengthPercentage, vertical: LengthPercentage) -> Self {
        let horizontal_value = match horizontal {
            LengthPercentage::Length(value) | LengthPercentage::Percentage(value) => value,
        };
        let vertical_value = match vertical {
            LengthPercentage::Length(value) | LengthPercentage::Percentage(value) => value,
        };
        let horizontal_is_length = matches!(horizontal, LengthPercentage::Length(_));
        let vertical_is_length = matches!(vertical, LengthPercentage::Length(_));
        Self {
            horizontal_value,
            vertical_value,
            flags: (if horizontal_is_length {
                Self::HORIZONTAL_LENGTH
            } else {
                0
            }) | (if vertical_is_length {
                Self::VERTICAL_LENGTH
            } else {
                0
            }),
        }
    }

    #[must_use]
    pub const fn from_edge_offsets(
        horizontal_offset: f32,
        vertical_offset: f32,
        horizontal_from_far_edge: bool,
        vertical_from_far_edge: bool,
    ) -> Self {
        Self::from_edge_positions(
            LengthPercentage::Length(horizontal_offset),
            LengthPercentage::Length(vertical_offset),
            horizontal_from_far_edge,
            vertical_from_far_edge,
        )
    }

    #[must_use]
    pub const fn from_edge_positions(
        horizontal_offset: LengthPercentage,
        vertical_offset: LengthPercentage,
        horizontal_from_far_edge: bool,
        vertical_from_far_edge: bool,
    ) -> Self {
        let horizontal_value = match horizontal_offset {
            LengthPercentage::Length(value) | LengthPercentage::Percentage(value) => value,
        };
        let vertical_value = match vertical_offset {
            LengthPercentage::Length(value) | LengthPercentage::Percentage(value) => value,
        };
        Self {
            horizontal_value,
            vertical_value,
            flags: (if matches!(horizontal_offset, LengthPercentage::Length(_)) {
                Self::HORIZONTAL_LENGTH
            } else {
                0
            }) | (if matches!(vertical_offset, LengthPercentage::Length(_)) {
                Self::VERTICAL_LENGTH
            } else {
                0
            }) | (if horizontal_from_far_edge {
                Self::HORIZONTAL_FROM_FAR_EDGE
            } else {
                0
            }) | (if vertical_from_far_edge {
                Self::VERTICAL_FROM_FAR_EDGE
            } else {
                0
            }),
        }
    }

    #[must_use]
    pub const fn horizontal(self) -> LengthPercentage {
        if self.flags & Self::HORIZONTAL_LENGTH != 0 {
            LengthPercentage::Length(self.horizontal_value)
        } else {
            LengthPercentage::Percentage(self.horizontal_value)
        }
    }

    #[must_use]
    pub const fn vertical(self) -> LengthPercentage {
        if self.flags & Self::VERTICAL_LENGTH != 0 {
            LengthPercentage::Length(self.vertical_value)
        } else {
            LengthPercentage::Percentage(self.vertical_value)
        }
    }

    #[must_use]
    pub const fn horizontal_from_far_edge(self) -> bool {
        self.flags & Self::HORIZONTAL_FROM_FAR_EDGE != 0
    }

    #[must_use]
    pub const fn vertical_from_far_edge(self) -> bool {
        self.flags & Self::VERTICAL_FROM_FAR_EDGE != 0
    }
}

impl fmt::Debug for ObjectPosition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let horizontal = self.horizontal();
        let vertical = self.vertical();
        let mut debug = f.debug_struct("ObjectPosition");
        match (horizontal, vertical) {
            (LengthPercentage::Percentage(horizontal), LengthPercentage::Percentage(vertical))
                if self.flags & (Self::HORIZONTAL_FROM_FAR_EDGE | Self::VERTICAL_FROM_FAR_EDGE)
                    == 0 =>
            {
                debug
                    .field("horizontal_percent", &horizontal)
                    .field("vertical_percent", &vertical);
            }
            _ => {
                debug
                    .field("horizontal", &horizontal)
                    .field("vertical", &vertical);
                if self.horizontal_from_far_edge() {
                    debug.field("horizontal_from_far_edge", &true);
                }
                if self.vertical_from_far_edge() {
                    debug.field("vertical_from_far_edge", &true);
                }
            }
        }
        debug.finish()
    }
}

impl Default for ObjectPosition {
    fn default() -> Self {
        Self::CENTER
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
    Start,
    End,
    Justify,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlignLast {
    #[default]
    Auto,
    Left,
    Center,
    Right,
    Start,
    End,
    Justify,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextJustify {
    #[default]
    Auto,
    None,
    InterWord,
    InterCharacter,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WhiteSpace {
    #[default]
    Normal,
    NoWrap,
    Pre,
    PreLine,
    PreWrap,
    BreakSpaces,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextTransformCase {
    #[default]
    None,
    Lowercase,
    Uppercase,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextTransform {
    #[default]
    None,
    Lowercase,
    Uppercase,
    FullWidth,
    FullSizeKana,
    FullWidthFullSizeKana,
}

impl TextTransform {
    pub const fn case(self) -> TextTransformCase {
        match self {
            Self::Lowercase => TextTransformCase::Lowercase,
            Self::Uppercase => TextTransformCase::Uppercase,
            Self::None | Self::FullWidth | Self::FullSizeKana | Self::FullWidthFullSizeKana => {
                TextTransformCase::None
            }
        }
    }

    pub const fn has_full_width(self) -> bool {
        matches!(self, Self::FullWidth | Self::FullWidthFullSizeKana)
    }

    pub const fn has_full_size_kana(self) -> bool {
        matches!(self, Self::FullSizeKana | Self::FullWidthFullSizeKana)
    }
}

/// The independently composable parts of a computed CSS text transform.
///
/// [`ComputedStyle::text_transform`] retains its original six-variant compatibility projection
/// and projects `capitalize` to `None`; query this value from
/// [`StyleTree::text_transform_components`] for the exact computed operations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextTransformComponents {
    case: TextTransformCase,
    capitalize: bool,
    full_width: bool,
    full_size_kana: bool,
}

impl TextTransformComponents {
    #[must_use]
    pub const fn new(case: TextTransformCase, full_width: bool, full_size_kana: bool) -> Self {
        Self {
            case,
            capitalize: false,
            full_width,
            full_size_kana,
        }
    }

    #[must_use]
    pub const fn new_with_capitalize(
        case: TextTransformCase,
        capitalize: bool,
        full_width: bool,
        full_size_kana: bool,
    ) -> Self {
        Self {
            case,
            capitalize,
            full_width,
            full_size_kana,
        }
    }

    #[must_use]
    pub const fn case(self) -> TextTransformCase {
        self.case
    }

    #[must_use]
    pub const fn has_capitalize(self) -> bool {
        self.capitalize
    }

    #[must_use]
    pub const fn has_full_width(self) -> bool {
        self.full_width
    }

    #[must_use]
    pub const fn has_full_size_kana(self) -> bool {
        self.full_size_kana
    }

    const fn from_legacy(transform: TextTransform) -> Self {
        Self::new(
            transform.case(),
            transform.has_full_width(),
            transform.has_full_size_kana(),
        )
    }

    const fn legacy_projection(self) -> TextTransform {
        match self.case {
            TextTransformCase::Lowercase => TextTransform::Lowercase,
            TextTransformCase::Uppercase => TextTransform::Uppercase,
            TextTransformCase::None if self.capitalize => TextTransform::None,
            TextTransformCase::None => match (self.full_width, self.full_size_kana) {
                (true, true) => TextTransform::FullWidthFullSizeKana,
                (true, false) => TextTransform::FullWidth,
                (false, true) => TextTransform::FullSizeKana,
                (false, false) => TextTransform::None,
            },
        }
    }
}

/// A finite non-negative CSS `tab-size` value.
// The sign bit records the unit because accepted values are finite and non-negative.
#[repr(transparent)]
#[derive(Clone, Copy, PartialEq)]
pub struct TabSize(u32);

impl TabSize {
    const LENGTH_BIT: u32 = 1 << 31;

    /// Creates a tab interval measured in multiples of the block container's space advance.
    pub fn number(value: f32) -> Option<Self> {
        Self::new(value, false)
    }

    /// Creates a tab interval measured in CSS pixels.
    pub fn length(value: f32) -> Option<Self> {
        Self::new(value, true)
    }

    fn new(value: f32, is_length: bool) -> Option<Self> {
        if !value.is_finite() || value < 0.0 {
            return None;
        }
        let value_bits = value.to_bits() & !Self::LENGTH_BIT;
        Some(Self(
            value_bits | if is_length { Self::LENGTH_BIT } else { 0 },
        ))
    }

    pub const fn is_length(self) -> bool {
        self.0 & Self::LENGTH_BIT != 0
    }

    pub const fn value(self) -> f32 {
        f32::from_bits(self.0 & !Self::LENGTH_BIT)
    }

    pub fn interval(self, space_advance: f32) -> f32 {
        if self.is_length() {
            self.value()
        } else {
            let interval = f64::from(space_advance) * f64::from(self.value());
            if interval.is_finite() && interval > f64::from(f32::MAX) {
                f32::MAX
            } else {
                interval as f32
            }
        }
    }
}

impl fmt::Debug for TabSize {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_tuple(if self.is_length() { "Length" } else { "Number" })
            .field(&self.value())
            .finish()
    }
}

impl Default for TabSize {
    fn default() -> Self {
        Self(8.0_f32.to_bits())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OverflowWrap {
    #[default]
    Normal,
    Anywhere,
    BreakWord,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WordBreak {
    #[default]
    Normal,
    KeepAll,
    BreakAll,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LineBreak {
    #[default]
    Auto,
    Loose,
    Normal,
    Strict,
    Anywhere,
}

/// Supported inherited CSS Text `hyphens` values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hyphens {
    /// Suppress line-break opportunities introduced by U+00AD.
    None,
    /// Allow explicit U+00AD opportunities and show U+2010 for supported breaks.
    #[default]
    Manual,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VerticalAlign {
    #[default]
    Baseline,
    Top,
    Bottom,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LengthPercentage {
    Length(f32),
    Percentage(f32),
}

impl LengthPercentage {
    #[must_use]
    pub fn resolve(self, basis: f32) -> Option<f32> {
        match self {
            Self::Length(value) => value.is_finite().then_some(value),
            Self::Percentage(value) if value.is_finite() && basis.is_finite() => {
                let resolved = f64::from(value) * f64::from(basis.max(0.0)) / 100.0;
                (resolved.is_finite()
                    && resolved >= f64::from(f32::MIN)
                    && resolved <= f64::from(f32::MAX))
                .then_some(resolved as f32)
            }
            Self::Percentage(_) => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadiusPair {
    pub horizontal: LengthPercentage,
    pub vertical: LengthPercentage,
}

impl RadiusPair {
    pub const ZERO: Self = Self {
        horizontal: LengthPercentage::Length(0.0),
        vertical: LengthPercentage::Length(0.0),
    };

    #[must_use]
    pub const fn new(horizontal: LengthPercentage, vertical: LengthPercentage) -> Self {
        Self {
            horizontal,
            vertical,
        }
    }
}

impl Default for RadiusPair {
    fn default() -> Self {
        Self::ZERO
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Position {
    #[default]
    Static,
    Relative,
    Absolute,
    Fixed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LineHeight {
    #[default]
    Normal,
    Number(f32),
    Length(f32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BackgroundClip {
    #[default]
    BorderBox,
    PaddingBox,
    ContentBox,
}

impl BackgroundClip {
    #[must_use]
    pub fn insets(self, border: [f32; 4], padding: [f32; 4]) -> [f32; 4] {
        match self {
            Self::BorderBox => [0.0; 4],
            Self::PaddingBox => border,
            Self::ContentBox => [
                clip_edge_inset(border[0], padding[0]),
                clip_edge_inset(border[1], padding[1]),
                clip_edge_inset(border[2], padding[2]),
                clip_edge_inset(border[3], padding[3]),
            ],
        }
    }
}

fn clip_edge_inset(border: f32, padding: f32) -> f32 {
    let inset = border + padding;
    if inset.is_finite() { inset } else { f32::MAX }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ComputedStyle {
    pub display: Display,
    pub flex_direction: FlexDirection,
    pub flex_wrap: FlexWrap,
    pub order: i32,
    pub flex_basis: FlexBasis,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub visibility: Visibility,
    pub pointer_events: PointerEvents,
    pub user_select: UserSelect,
    pub overflow_x: Overflow,
    pub overflow_y: Overflow,
    pub justify_content: JustifyContent,
    pub align_content: AlignContent,
    pub align_items: AlignItems,
    pub align_self: AlignSelf,
    pub row_gap: LengthPercentage,
    pub column_gap: LengthPercentage,
    pub cursor: Cursor,
    pub box_sizing: BoxSizing,
    pub object_fit: ObjectFit,
    pub object_position: ObjectPosition,
    pub text_align: TextAlign,
    pub text_align_last: TextAlignLast,
    /// Base value; mixed calculations keep their additional percentage in the companion field.
    pub text_indent: LengthPercentage,
    /// Additional percentage retained by a mixed `text-indent: calc()` value.
    pub text_indent_percentage_component: f32,
    pub text_indent_each_line: bool,
    pub text_indent_hanging: bool,
    pub word_spacing: f32,
    pub letter_spacing: f32,
    pub white_space: WhiteSpace,
    pub text_transform: TextTransform,
    pub tab_size: TabSize,
    pub overflow_wrap: OverflowWrap,
    pub word_break: WordBreak,
    pub line_break: LineBreak,
    pub vertical_align: VerticalAlign,
    pub position: Position,
    pub relative_offset_x: f32,
    pub relative_offset_y: f32,
    pub color: Color,
    pub opacity: f32,
    pub caret_color: CaretColor,
    pub background: Color,
    pub background_clip: BackgroundClip,
    pub border: Border,
    pub outline: Outline,
    pub border_radii: [RadiusPair; 4],
    pub font_size: f32,
    pub line_height: LineHeight,
    pub font_weight: u16,
    pub italic: bool,
    pub text_decoration_line: TextDecorationLine,
    pub text_decoration_style: TextDecorationStyle,
    pub text_decoration_color: Color,
    pub width: Option<LengthPercentage>,
    pub width_auto: bool,
    pub height: Option<f32>,
    pub height_auto: bool,
    pub min_width: LengthPercentage,
    pub max_width: Option<LengthPercentage>,
    pub min_height: f32,
    pub max_height: Option<f32>,
    pub margin_top: f32,
    pub margin_right: f32,
    pub margin_bottom: f32,
    pub margin_left: f32,
    pub padding_top: f32,
    pub padding_right: f32,
    pub padding_bottom: f32,
    pub padding_left: f32,
}

const MEDIUM_FONT_SIZE_PX: f32 = 16.0;
const ABSOLUTE_FONT_SIZE_SCALES: [f64; 7] = [
    3.0 / 5.0,
    3.0 / 4.0,
    8.0 / 9.0,
    1.0,
    6.0 / 5.0,
    3.0 / 2.0,
    2.0,
];

impl Default for ComputedStyle {
    fn default() -> Self {
        Self {
            display: Display::Inline,
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::NoWrap,
            order: 0,
            flex_basis: FlexBasis::Auto,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            visibility: Visibility::Visible,
            pointer_events: PointerEvents::Auto,
            user_select: UserSelect::Auto,
            overflow_x: Overflow::Visible,
            overflow_y: Overflow::Visible,
            justify_content: JustifyContent::Normal,
            align_content: AlignContent::Stretch,
            align_items: AlignItems::Stretch,
            align_self: AlignSelf::Auto,
            row_gap: LengthPercentage::Length(0.0),
            column_gap: LengthPercentage::Length(0.0),
            cursor: Cursor::Auto,
            box_sizing: BoxSizing::ContentBox,
            object_fit: ObjectFit::Fill,
            object_position: ObjectPosition::CENTER,
            text_align: TextAlign::Left,
            text_align_last: TextAlignLast::Auto,
            text_indent: LengthPercentage::Length(0.0),
            text_indent_percentage_component: 0.0,
            text_indent_each_line: false,
            text_indent_hanging: false,
            word_spacing: 0.0,
            letter_spacing: 0.0,
            white_space: WhiteSpace::Normal,
            text_transform: TextTransform::None,
            tab_size: TabSize::default(),
            overflow_wrap: OverflowWrap::Normal,
            word_break: WordBreak::Normal,
            line_break: LineBreak::Auto,
            vertical_align: VerticalAlign::Baseline,
            position: Position::Static,
            relative_offset_x: 0.0,
            relative_offset_y: 0.0,
            color: Color::BLACK,
            opacity: 1.0,
            caret_color: CaretColor::Auto,
            background: Color::TRANSPARENT,
            background_clip: BackgroundClip::BorderBox,
            border: Border::default(),
            outline: Outline::default(),
            border_radii: [RadiusPair::ZERO; 4],
            font_size: MEDIUM_FONT_SIZE_PX,
            line_height: LineHeight::Normal,
            font_weight: 400,
            italic: false,
            text_decoration_line: TextDecorationLine::None,
            text_decoration_style: TextDecorationStyle::Solid,
            text_decoration_color: Color::BLACK,
            width: None,
            width_auto: false,
            height: None,
            height_auto: false,
            min_width: LengthPercentage::Length(0.0),
            max_width: None,
            min_height: 0.0,
            max_height: None,
            margin_top: 0.0,
            margin_right: 0.0,
            margin_bottom: 0.0,
            margin_left: 0.0,
            padding_top: 0.0,
            padding_right: 0.0,
            padding_bottom: 0.0,
            padding_left: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CanvasBackground {
    pub color: Color,
    pub source: Option<NodeId>,
}

impl Default for CanvasBackground {
    fn default() -> Self {
        Self {
            color: Color::WHITE,
            source: None,
        }
    }
}

/// Overflow values applied to the page viewport, plus the element whose used overflow becomes
/// visible after propagation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ViewportOverflow {
    pub source: Option<NodeId>,
    pub x: Overflow,
    pub y: Overflow,
}

impl Default for ViewportOverflow {
    fn default() -> Self {
        Self {
            source: None,
            x: Overflow::Auto,
            y: Overflow::Auto,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct StyleTree {
    styles: Vec<ComputedStyle>,
    text_transform_overrides: Vec<TextTransformOverride>,
    turkic_case_mapping_nodes: Vec<NodeId>,
    text_justify_overrides: Vec<TextJustifyOverride>,
    cjk_line_break_writing_systems: Vec<NodeId>,
    hyphens_none: Vec<NodeId>,
    has_lowercase_text_transform: bool,
    has_capitalize_text_transform: bool,
    has_turkic_lowercase_text_transform: bool,
    placeholder_colors: Vec<(NodeId, Color)>,
    placeholder_decorations: Vec<(NodeId, TextDecorationLine, TextDecorationStyle, Color)>,
    placeholder_text_transform_overrides: Vec<(NodeId, TextTransformComponents)>,
    scrollbar_overrides: Vec<ScrollbarStyleOverride>,
    overscroll_overrides: Vec<OverscrollBehaviorOverride>,
    absolute_inset_overrides: Vec<AbsoluteInsetOverride>,
    focus_target: Option<NodeId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TextTransformOverride {
    node: NodeId,
    components: TextTransformComponents,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TextJustifyOverride {
    node: NodeId,
    value: TextJustify,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ScrollbarStyleOverride {
    node: NodeId,
    width: Option<ScrollbarWidthValue>,
    color: Option<ScrollbarColorValue>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OverscrollBehaviorOverride {
    node: NodeId,
    x: Option<OverscrollBehaviorValue>,
    y: Option<OverscrollBehaviorValue>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AbsoluteInsetOverride {
    node: NodeId,
    right: bool,
    bottom: bool,
    horizontal_percentage: bool,
    vertical_percentage: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AbsoluteInsetEdges {
    pub right: bool,
    pub bottom: bool,
    pub horizontal_percentage: bool,
    pub vertical_percentage: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StyleMemoryStats {
    pub record_count: usize,
    pub record_buffer_capacity_bytes: usize,
    pub text_transform_override_count: usize,
    pub text_transform_override_buffer_capacity_bytes: usize,
    pub text_justify_override_count: usize,
    pub text_justify_override_buffer_capacity_bytes: usize,
    pub placeholder_color_count: usize,
    pub placeholder_color_buffer_capacity_bytes: usize,
    pub placeholder_decoration_count: usize,
    pub placeholder_decoration_buffer_capacity_bytes: usize,
    pub placeholder_text_transform_count: usize,
    pub placeholder_text_transform_buffer_capacity_bytes: usize,
    pub scrollbar_override_count: usize,
    pub scrollbar_override_buffer_capacity_bytes: usize,
    pub overscroll_override_count: usize,
    pub overscroll_override_buffer_capacity_bytes: usize,
    pub absolute_inset_override_count: usize,
    pub absolute_inset_override_buffer_capacity_bytes: usize,
    pub cjk_line_break_writing_system_count: usize,
    pub cjk_line_break_writing_system_buffer_capacity_bytes: usize,
    pub hyphens_none_count: usize,
    pub hyphens_none_buffer_capacity_bytes: usize,
}

impl StyleMemoryStats {
    #[must_use]
    pub fn accounted_bytes(self) -> usize {
        self.record_buffer_capacity_bytes
            .saturating_add(self.text_transform_override_buffer_capacity_bytes)
            .saturating_add(self.text_justify_override_buffer_capacity_bytes)
            .saturating_add(self.placeholder_color_buffer_capacity_bytes)
            .saturating_add(self.placeholder_decoration_buffer_capacity_bytes)
            .saturating_add(self.placeholder_text_transform_buffer_capacity_bytes)
            .saturating_add(self.scrollbar_override_buffer_capacity_bytes)
            .saturating_add(self.overscroll_override_buffer_capacity_bytes)
            .saturating_add(self.absolute_inset_override_buffer_capacity_bytes)
            .saturating_add(self.cjk_line_break_writing_system_buffer_capacity_bytes)
            .saturating_add(self.hyphens_none_buffer_capacity_bytes)
    }
}

impl StyleTree {
    #[must_use]
    pub fn len(&self) -> usize {
        self.styles.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.styles.is_empty()
    }

    #[must_use]
    pub fn memory_stats(&self) -> StyleMemoryStats {
        StyleMemoryStats {
            record_count: self.styles.len(),
            record_buffer_capacity_bytes: self
                .styles
                .capacity()
                .saturating_mul(std::mem::size_of::<ComputedStyle>()),
            text_transform_override_count: self
                .text_transform_overrides
                .len()
                .saturating_add(self.turkic_case_mapping_nodes.len()),
            text_transform_override_buffer_capacity_bytes: self
                .text_transform_overrides
                .capacity()
                .saturating_mul(std::mem::size_of::<TextTransformOverride>())
                .saturating_add(
                    self.turkic_case_mapping_nodes
                        .capacity()
                        .saturating_mul(std::mem::size_of::<NodeId>()),
                ),
            text_justify_override_count: self.text_justify_overrides.len(),
            text_justify_override_buffer_capacity_bytes: self
                .text_justify_overrides
                .capacity()
                .saturating_mul(std::mem::size_of::<TextJustifyOverride>()),
            cjk_line_break_writing_system_count: self.cjk_line_break_writing_systems.len(),
            cjk_line_break_writing_system_buffer_capacity_bytes: self
                .cjk_line_break_writing_systems
                .capacity()
                .saturating_mul(std::mem::size_of::<NodeId>()),
            hyphens_none_count: self.hyphens_none.len(),
            hyphens_none_buffer_capacity_bytes: self
                .hyphens_none
                .capacity()
                .saturating_mul(std::mem::size_of::<NodeId>()),
            placeholder_color_count: self.placeholder_colors.len(),
            placeholder_color_buffer_capacity_bytes: self
                .placeholder_colors
                .capacity()
                .saturating_mul(std::mem::size_of::<(NodeId, Color)>()),
            placeholder_decoration_count: self.placeholder_decorations.len(),
            placeholder_decoration_buffer_capacity_bytes: self
                .placeholder_decorations
                .capacity()
                .saturating_mul(std::mem::size_of::<(
                    NodeId,
                    TextDecorationLine,
                    TextDecorationStyle,
                    Color,
                )>()),
            placeholder_text_transform_count: self.placeholder_text_transform_overrides.len(),
            placeholder_text_transform_buffer_capacity_bytes: self
                .placeholder_text_transform_overrides
                .capacity()
                .saturating_mul(std::mem::size_of::<(NodeId, TextTransformComponents)>()),
            scrollbar_override_count: self.scrollbar_overrides.len(),
            scrollbar_override_buffer_capacity_bytes: self
                .scrollbar_overrides
                .capacity()
                .saturating_mul(std::mem::size_of::<ScrollbarStyleOverride>()),
            overscroll_override_count: self.overscroll_overrides.len(),
            overscroll_override_buffer_capacity_bytes: self
                .overscroll_overrides
                .capacity()
                .saturating_mul(std::mem::size_of::<OverscrollBehaviorOverride>()),
            absolute_inset_override_count: self.absolute_inset_overrides.len(),
            absolute_inset_override_buffer_capacity_bytes: self
                .absolute_inset_overrides
                .capacity()
                .saturating_mul(std::mem::size_of::<AbsoluteInsetOverride>()),
        }
    }

    #[must_use]
    pub fn get(&self, node: NodeId) -> ComputedStyle {
        self.styles[node.index()]
    }

    /// Returns whether the nearest supported language tag implies Chinese or Japanese writing.
    #[must_use]
    pub fn has_cjk_line_break_writing_system(&self, node: NodeId) -> bool {
        self.cjk_line_break_writing_systems
            .binary_search_by_key(&node.index(), |candidate| candidate.index())
            .is_ok()
    }

    /// Returns the supported inherited `hyphens` value for a node.
    #[must_use]
    pub fn hyphens(&self, node: NodeId) -> Hyphens {
        if self
            .hyphens_none
            .binary_search_by_key(&node.index(), |candidate| candidate.index())
            .is_ok()
        {
            Hyphens::None
        } else {
            Hyphens::Manual
        }
    }

    /// Returns the exact case, full-width and full-size-kana operations for a node.
    #[must_use]
    pub fn text_transform_components(&self, node: NodeId) -> TextTransformComponents {
        self.text_transform_for_node(node).0
    }

    /// Returns the computed transform components and supported Turkic casing context for a node.
    /// Editable text controls and placeholder hints are included when their displayed text uses
    /// case mapping.
    #[must_use]
    pub fn text_transform_for_node(&self, node: NodeId) -> (TextTransformComponents, bool) {
        let components = self
            .text_transform_overrides
            .binary_search_by_key(&node.index(), |value| value.node.index())
            .ok()
            .and_then(|index| self.text_transform_overrides.get(index).copied())
            .map_or_else(
                || TextTransformComponents::from_legacy(self.get(node).text_transform),
                |value| value.components,
            );
        let turkic_case_mapping = !self.turkic_case_mapping_nodes.is_empty()
            && self
                .turkic_case_mapping_nodes
                .binary_search_by_key(&node.index(), |candidate| candidate.index())
                .is_ok();
        (components, turkic_case_mapping)
    }

    /// Returns the supported inherited justification mode for a node.
    #[must_use]
    pub fn text_justify(&self, node: NodeId) -> TextJustify {
        self.text_justify_overrides
            .binary_search_by_key(&node.index(), |value| value.node.index())
            .ok()
            .and_then(|index| self.text_justify_overrides.get(index).copied())
            .map_or(TextJustify::Auto, |value| value.value)
    }

    /// Returns whether a visible text node needs adjacent-text Final_Sigma context.
    #[must_use]
    pub const fn has_lowercase_text_transform(&self) -> bool {
        self.has_lowercase_text_transform
    }

    /// Returns whether a visible text node needs adjacent-text capitalization context.
    #[must_use]
    pub const fn has_capitalize_text_transform(&self) -> bool {
        self.has_capitalize_text_transform
    }

    /// Returns whether a visible Turkish/Azerbaijani lowercase text node needs context mapping.
    #[must_use]
    pub const fn has_turkic_lowercase_text_transform(&self) -> bool {
        self.has_turkic_lowercase_text_transform
    }

    /// Returns whether a supported absolute block is anchored to its right or bottom inset.
    #[must_use]
    pub fn absolute_inset_edges(&self, node: NodeId) -> AbsoluteInsetEdges {
        self.absolute_inset_overrides
            .binary_search_by_key(&node.index(), |inset| inset.node.index())
            .ok()
            .and_then(|index| self.absolute_inset_overrides.get(index).copied())
            .map_or(AbsoluteInsetEdges::default(), |inset| AbsoluteInsetEdges {
                right: inset.right,
                bottom: inset.bottom,
                horizontal_percentage: inset.horizontal_percentage,
                vertical_percentage: inset.vertical_percentage,
            })
    }

    /// Returns the CSS Scrollbars Level 1 values for a scroll container.
    ///
    /// `scrollbar-color` is inherited, so the nearest explicit ancestor value is used. A caller
    /// that maps the document element to the viewport must query that element's style, as required
    /// by the CSS Scrollbars root propagation rules. Inherited `currentColor` resolves against the
    /// queried node's computed color; explicit `scrollbar-width: inherit` follows ancestor widths.
    #[must_use]
    pub fn scrollbar_style(&self, document: &Document, node: NodeId) -> ScrollbarStyle {
        if document.node(node).is_none() {
            return ScrollbarStyle::default();
        }
        let width = match self.scrollbar_override(node).and_then(|style| style.width) {
            Some(ScrollbarWidthValue::Value(width)) => width,
            Some(ScrollbarWidthValue::Inherit) => {
                let mut width = ScrollbarWidth::Auto;
                let mut ancestor = document
                    .node(node)
                    .and_then(|document_node| document_node.parent());
                while let Some(ancestor_id) = ancestor {
                    let Some(ancestor_node) = document.node(ancestor_id) else {
                        break;
                    };
                    match self
                        .scrollbar_override(ancestor_id)
                        .and_then(|style| style.width)
                    {
                        Some(ScrollbarWidthValue::Value(value)) => {
                            width = value;
                            break;
                        }
                        Some(ScrollbarWidthValue::Inherit) => {
                            ancestor = ancestor_node.parent();
                        }
                        None => break,
                    }
                }
                width
            }
            None => ScrollbarWidth::Auto,
        };

        let target_color = self.get(node).color;
        let mut ancestor = Some(node);
        let mut color = ScrollbarColor::Auto;
        while let Some(node) = ancestor {
            let Some(document_node) = document.node(node) else {
                break;
            };
            match self.scrollbar_override(node).and_then(|style| style.color) {
                Some(ScrollbarColorValue::Auto) => break,
                Some(ScrollbarColorValue::Inherit) | None => {}
                Some(ScrollbarColorValue::Explicit { thumb, track }) => {
                    color = ScrollbarColor::Explicit {
                        thumb: thumb.unwrap_or(target_color),
                        track: track.unwrap_or(target_color),
                    };
                    break;
                }
            }
            ancestor = document_node.parent();
        }

        ScrollbarStyle { width, color }
    }

    fn scrollbar_override(&self, node: NodeId) -> Option<ScrollbarStyleOverride> {
        self.scrollbar_overrides
            .binary_search_by_key(&node.index(), |style| style.node.index())
            .ok()
            .and_then(|index| self.scrollbar_overrides.get(index).copied())
    }

    /// Returns the physical overscroll behavior axes for an element.
    ///
    /// The property is not inherited. Explicit `inherit` values walk the DOM ancestor chain;
    /// absent values use `auto`.
    #[must_use]
    pub fn overscroll_behavior(&self, document: &Document, node: NodeId) -> OverscrollBehaviorAxes {
        if document.node(node).is_none() {
            return OverscrollBehaviorAxes::default();
        }
        let override_for = |node: NodeId| {
            self.overscroll_overrides
                .binary_search_by_key(&node.index(), |style| style.node.index())
                .ok()
                .and_then(|index| self.overscroll_overrides.get(index).copied())
        };
        let resolve_axis = |x_axis: bool| {
            let mut current = Some(node);
            while let Some(node) = current {
                let Some(document_node) = document.node(node) else {
                    break;
                };
                let value =
                    override_for(node).and_then(|style| if x_axis { style.x } else { style.y });
                match value {
                    Some(OverscrollBehaviorValue::Value(value)) => return value,
                    Some(OverscrollBehaviorValue::Inherit) => current = document_node.parent(),
                    None => return OverscrollBehavior::Auto,
                }
            }
            OverscrollBehavior::Auto
        };

        OverscrollBehaviorAxes {
            x: resolve_axis(true),
            y: resolve_axis(false),
        }
    }

    #[must_use]
    pub const fn focus_target(&self) -> Option<NodeId> {
        self.focus_target
    }

    #[must_use]
    pub fn placeholder_color(&self, node: NodeId) -> Option<Color> {
        self.placeholder_colors
            .binary_search_by_key(&node.index(), |(stored_node, _)| stored_node.index())
            .ok()
            .and_then(|index| self.placeholder_colors.get(index).map(|(_, color)| *color))
    }

    #[must_use]
    pub fn placeholder_text_decoration(
        &self,
        node: NodeId,
    ) -> Option<(TextDecorationLine, TextDecorationStyle, Color)> {
        self.placeholder_decorations
            .binary_search_by_key(&node.index(), |(stored_node, ..)| stored_node.index())
            .ok()
            .and_then(|index| {
                self.placeholder_decorations
                    .get(index)
                    .map(|(_, line, style, color)| (*line, *style, *color))
            })
    }

    #[must_use]
    pub fn placeholder_text_transform_components(
        &self,
        node: NodeId,
    ) -> Option<TextTransformComponents> {
        self.placeholder_text_transform_overrides
            .binary_search_by_key(&node.index(), |(stored_node, _)| stored_node.index())
            .ok()
            .and_then(|index| {
                self.placeholder_text_transform_overrides
                    .get(index)
                    .map(|(_, components)| *components)
            })
    }

    #[must_use]
    pub fn has_same_computed_values(&self, other: &Self) -> bool {
        self.styles == other.styles
            && self.text_transform_overrides == other.text_transform_overrides
            && self.turkic_case_mapping_nodes == other.turkic_case_mapping_nodes
            && self.placeholder_colors == other.placeholder_colors
            && self.placeholder_decorations == other.placeholder_decorations
            && self.placeholder_text_transform_overrides
                == other.placeholder_text_transform_overrides
            && self.scrollbar_overrides == other.scrollbar_overrides
            && self.overscroll_overrides == other.overscroll_overrides
            && self.absolute_inset_overrides == other.absolute_inset_overrides
    }

    #[must_use]
    pub fn canvas_background(&self, document: &Document) -> CanvasBackground {
        let Some(root) = root_element(document) else {
            return CanvasBackground::default();
        };
        let root_style = self.get(root);
        if root_style.display == Display::None {
            return CanvasBackground::default();
        }
        if root_style.background.a != 0 {
            return CanvasBackground {
                color: root_style.background,
                source: Some(root),
            };
        }

        let Some(body) = document.children(root).find(|id| {
            matches!(document.node(*id).map(|node| node.kind()),
                Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("body"))
        }) else {
            return CanvasBackground::default();
        };
        let body_style = self.get(body);
        if body_style.display == Display::None || body_style.background.a == 0 {
            return CanvasBackground::default();
        }
        CanvasBackground {
            color: body_style.background,
            source: Some(body),
        }
    }

    /// Resolves the CSS Overflow Level 3 values propagated from the document element to the
    /// viewport. For HTML, the first displayed body child supplies the values when both computed
    /// root axes are visible. The propagated element's own used overflow is visible.
    #[must_use]
    pub fn viewport_overflow(&self, document: &Document) -> ViewportOverflow {
        let Some(root) = document_element(document) else {
            return ViewportOverflow::default();
        };
        let root_style = self.get(root);
        if root_style.display == Display::None {
            return ViewportOverflow::default();
        }

        let source = if is_html_element(document, root)
            && root_style.overflow_x == Overflow::Visible
            && root_style.overflow_y == Overflow::Visible
        {
            document.children(root).find(|id| {
                matches!(document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element))
                        if element.tag_name.eq_ignore_ascii_case("body")
                            && self.get(*id).display != Display::None)
            })
        } else {
            None
        }
        .unwrap_or(root);
        let source_style = self.get(source);

        ViewportOverflow {
            source: Some(source),
            x: viewport_used_overflow(source_style.overflow_x),
            y: viewport_used_overflow(source_style.overflow_y),
        }
    }

    #[must_use]
    pub fn canvas_cursor(&self, document: &Document) -> Option<Cursor> {
        let root = root_element(document)?;
        let style = self.get(root);
        (style.display != Display::None).then_some(style.cursor)
    }
}

fn root_element(document: &Document) -> Option<NodeId> {
    document.children(document.root()).find(|id| {
        matches!(document.node(*id).map(|node| node.kind()),
            Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("html"))
    })
}

fn document_element(document: &Document) -> Option<NodeId> {
    document.children(document.root()).find(|id| {
        matches!(
            document.node(*id).map(|node| node.kind()),
            Some(NodeKind::Element(_))
        )
    })
}

fn is_html_element(document: &Document, node: NodeId) -> bool {
    matches!(document.node(node).map(|node| node.kind()),
        Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("html"))
}

const fn viewport_used_overflow(value: Overflow) -> Overflow {
    match value {
        Overflow::Visible => Overflow::Auto,
        Overflow::Clip => Overflow::Hidden,
        value => value,
    }
}

#[must_use]
pub fn compute_styles(document: &Document) -> StyleTree {
    compute_styles_with_linked_stylesheets(document, &[])
        .expect("an empty linked stylesheet source list is valid")
}

/// Computes styles with the hovered node and its element ancestors matching `:hover`.
///
/// A text-node target contributes its element ancestors. The hovered state is derived into
/// per-pass selector scratch and is not retained with the document or computed styles.
#[must_use]
pub fn compute_styles_with_hover_target(
    document: &Document,
    hover_target: Option<NodeId>,
) -> StyleTree {
    compute_styles_with_interaction_state(
        document,
        StyleInteractionState {
            hover_target,
            ..StyleInteractionState::default()
        },
    )
}

/// Computes styles with explicit hover, focus, and active targets for interactive content.
#[must_use]
pub fn compute_styles_with_interaction_state(
    document: &Document,
    interaction: StyleInteractionState,
) -> StyleTree {
    compute_styles_with_media_viewport(document, &[], None, interaction)
        .expect("an empty linked stylesheet source list is valid")
}

/// Computes styles using already available, active linked stylesheet text.
///
/// Sources are attached to their `<link>` node, so stylesheet order follows DOM tree order even
/// when source text becomes available in a different order. This function does not fetch text or
/// evaluate linked `media` attributes or select an alternate stylesheet set. CSS `@media` groups
/// can match media types, but viewport features require the viewport-aware entry point. Disabled
/// and alternate links are rejected. Callers must supply only the active sources for the current
/// document generation.
pub fn compute_styles_with_linked_stylesheets(
    document: &Document,
    linked_sources: &[LinkedStylesheetSource<'_>],
) -> Result<StyleTree, LinkedStylesheetError> {
    compute_styles_with_media_viewport(
        document,
        linked_sources,
        None,
        StyleInteractionState::default(),
    )
}

/// Computes styles using stylesheet media queries and CSS sizing against the current viewport.
///
/// Linked-source order still follows each source's `<link>` node in the DOM. Link and embedded
/// `<style>` `media` attributes and CSS `@media` groups use a screen environment: `all` and
/// `screen` match, while a positive `print` query does not. The evaluator also supports
/// comma-separated query lists, `not`/`only`, pixel `width`/`height` features with `min-` and
/// `max-` bounds, and `orientation: portrait` or `orientation: landscape`. This also resolves
/// `vw` and `vh` lengths in the supported width/height sizing properties. A missing media
/// attribute applies unconditionally; an explicitly empty `<style media>` value does not match.
/// Unsupported or invalid queries do not match.
pub fn compute_styles_with_linked_stylesheets_for_viewport(
    document: &Document,
    linked_sources: &[LinkedStylesheetSource<'_>],
    viewport: MediaViewport,
) -> Result<StyleTree, LinkedStylesheetError> {
    compute_styles_with_media_viewport(
        document,
        linked_sources,
        Some(viewport),
        StyleInteractionState::default(),
    )
}

/// Computes viewport-aware styles with `:hover` matching the target and its element ancestors.
///
/// A text-node target contributes its element ancestors. The hovered state is derived into
/// per-pass selector scratch and is not retained with the document or computed styles.
pub fn compute_styles_with_linked_stylesheets_for_viewport_and_hover_target(
    document: &Document,
    linked_sources: &[LinkedStylesheetSource<'_>],
    viewport: MediaViewport,
    hover_target: Option<NodeId>,
) -> Result<StyleTree, LinkedStylesheetError> {
    compute_styles_with_linked_stylesheets_for_viewport_and_interaction_state(
        document,
        linked_sources,
        viewport,
        StyleInteractionState {
            hover_target,
            ..StyleInteractionState::default()
        },
    )
}

/// Computes viewport-aware styles with explicit CSS hover, focus, and active targets.
pub fn compute_styles_with_linked_stylesheets_for_viewport_and_interaction_state(
    document: &Document,
    linked_sources: &[LinkedStylesheetSource<'_>],
    viewport: MediaViewport,
    interaction: StyleInteractionState,
) -> Result<StyleTree, LinkedStylesheetError> {
    compute_styles_with_media_viewport(document, linked_sources, Some(viewport), interaction)
}

fn compute_styles_with_media_viewport(
    document: &Document,
    linked_sources: &[LinkedStylesheetSource<'_>],
    media_viewport: Option<MediaViewport>,
    interaction: StyleInteractionState,
) -> Result<StyleTree, LinkedStylesheetError> {
    let linked_sources = validate_linked_stylesheets(document, linked_sources)?;
    let (mut author_rules, element_count) =
        author_styles_with_linked_sources(document, &linked_sources, media_viewport);
    css::assign_general_sibling_slots(&mut author_rules);
    let general_sibling_prefix_index = css::GeneralSiblingPrefixIndex::new(&author_rules);
    if should_build_author_rule_index(author_rules.len(), element_count) {
        let index = css::RuleIndex::new(&author_rules);
        if index.is_selective() {
            let resolver = IndexedAuthorStyleResolver {
                rules: &author_rules,
                index,
                candidate_rule_ids: Vec::new(),
            };
            return Ok(compute_styles_with_resolver(
                document,
                resolver,
                interaction,
                media_viewport,
                &general_sibling_prefix_index,
            ));
        }
    }
    Ok(compute_styles_with_resolver(
        document,
        ScanningAuthorStyleResolver(&author_rules),
        interaction,
        media_viewport,
        &general_sibling_prefix_index,
    ))
}

fn should_build_author_rule_index(rule_count: usize, element_count: usize) -> bool {
    rule_count.saturating_mul(element_count) >= MIN_AUTHOR_SELECTOR_CHECKS_FOR_INDEX
}

struct StyleTraversalFrame {
    node_id: NodeId,
    inherited: ComputedStyle,
    inherited_hyphens: Hyphens,
    inherited_text_justify: TextJustify,
    inherited_text_transform_components: TextTransformComponents,
    inherited_cjk_line_break_writing_system: bool,
    inherited_turkic_case_mapping: bool,
    hidden_by_ancestor: bool,
    parent_summary: Option<NodeId>,
    parent_details_closed: bool,
}

fn compute_styles_with_resolver(
    resolver_document: &Document,
    mut resolver: impl AuthorStyleResolver,
    interaction: StyleInteractionState,
    media_viewport: Option<MediaViewport>,
    general_sibling_prefix_index: &css::GeneralSiblingPrefixIndex<'_>,
) -> StyleTree {
    let mut styles = vec![ComputedStyle::default(); resolver_document.len()];
    let mut hyphens_none = Vec::new();
    let mut text_justify_overrides = Vec::new();
    let mut text_transform_overrides = Vec::new();
    let mut turkic_case_mapping_nodes = Vec::new();
    let mut cjk_line_break_writing_systems = Vec::new();
    let mut has_lowercase_text_transform = false;
    let mut has_capitalize_text_transform = false;
    let mut has_turkic_lowercase_text_transform = false;
    let mut placeholder_colors = Vec::new();
    let mut placeholder_decorations = Vec::new();
    let mut placeholder_text_transform_overrides = Vec::new();
    let mut scrollbar_overrides = Vec::new();
    let mut overscroll_overrides = Vec::new();
    let mut absolute_inset_overrides = Vec::new();
    let mut candidates = Vec::new();
    let mut selector_scratch = css::SelectorMatchScratch::default();
    selector_scratch.set_interaction_targets(resolver_document, interaction);
    let root_style = ComputedStyle {
        display: Display::Block,
        ..ComputedStyle::default()
    };
    let root_element = document_element(resolver_document);
    let mut root_font_size = MEDIUM_FONT_SIZE_PX;
    let mut stack = vec![StyleTraversalFrame {
        node_id: resolver_document.root(),
        inherited: root_style,
        inherited_hyphens: Hyphens::Manual,
        inherited_text_justify: TextJustify::Auto,
        inherited_text_transform_components: TextTransformComponents::default(),
        inherited_cjk_line_break_writing_system: false,
        inherited_turkic_case_mapping: false,
        hidden_by_ancestor: false,
        parent_summary: None,
        parent_details_closed: false,
    }];

    while let Some(StyleTraversalFrame {
        node_id,
        inherited,
        inherited_hyphens,
        inherited_text_justify,
        inherited_text_transform_components,
        inherited_cjk_line_break_writing_system,
        inherited_turkic_case_mapping,
        hidden_by_ancestor,
        parent_summary,
        parent_details_closed,
    }) = stack.pop()
    {
        let Some(node) = resolver_document.node(node_id) else {
            continue;
        };
        let mut computed_hyphens = inherited_hyphens;
        let mut computed_text_justify = inherited_text_justify;
        let mut computed_text_transform_components = inherited_text_transform_components;
        let cjk_line_break_writing_system = match node.kind() {
            NodeKind::Element(element) => element
                .attributes
                .iter()
                .find(|attribute| attribute.name.eq_ignore_ascii_case("lang"))
                .map_or(inherited_cjk_line_break_writing_system, |attribute| {
                    css::has_cjk_line_break_writing_system(&attribute.value)
                }),
            NodeKind::Document | NodeKind::Text(_) => inherited_cjk_line_break_writing_system,
        };
        let turkic_case_mapping = match node.kind() {
            NodeKind::Element(element) => element
                .attributes
                .iter()
                .find(|attribute| attribute.name.eq_ignore_ascii_case("lang"))
                .map_or(inherited_turkic_case_mapping, |attribute| {
                    css::has_turkic_case_mapping(&attribute.value)
                }),
            NodeKind::Document | NodeKind::Text(_) => inherited_turkic_case_mapping,
        };
        let hidden_by_details = parent_details_closed && parent_summary != Some(node_id);
        let hidden = hidden_by_ancestor || hidden_by_details;
        let mut placeholder_has_case_transform = false;
        let mut computed = match node.kind() {
            NodeKind::Document => root_style,
            NodeKind::Text(_) => inherited,
            NodeKind::Element(element) => {
                let mut computed = user_agent_style(
                    &element.tag_name,
                    inherited,
                    element.tag_name.as_ref() == "a"
                        && element
                            .attributes
                            .iter()
                            .any(|attribute| &*attribute.name == "href"),
                );
                if parent_summary == Some(node_id) {
                    computed.cursor = Cursor::Pointer;
                }
                if is_button_input_element(element) {
                    apply_button_input_user_agent_style(&mut computed);
                } else if is_text_input_element(element)
                    || element.tag_name.eq_ignore_ascii_case("textarea")
                {
                    apply_text_input_user_agent_style(&mut computed);
                }
                let has_element_parent = node
                    .parent()
                    .and_then(|parent| resolver_document.node(parent))
                    .is_some_and(|parent| matches!(parent.kind(), NodeKind::Element(_)));
                let is_root_element = Some(node_id) == root_element;
                let inherited_border = has_element_parent.then_some(inherited.border);
                let mut cascade_scratch = CandidateScratch {
                    inherited_color: inherited.color,
                    inherited_background: inherited.background,
                    inherited_background_clip: inherited.background_clip,
                    inherited_outline: inherited.outline,
                    inherited_border,
                    inherited_border_radii: has_element_parent.then_some(inherited.border_radii),
                    ..CandidateScratch::default()
                };
                candidates.clear();
                resolver.append_candidates(
                    resolver_document,
                    node_id,
                    element,
                    css::SelectorTarget::Element,
                    &mut candidates,
                    &mut selector_scratch,
                );
                general_sibling_prefix_index.mark_prefix_matches(
                    resolver_document,
                    node_id,
                    element,
                    &mut selector_scratch,
                );
                if let Some(inline_style) = element
                    .attributes
                    .iter()
                    .find(|attribute| attribute.name.eq_ignore_ascii_case("style"))
                {
                    candidates.extend(
                        css::parse_declarations_with_importance_for_viewport(
                            &inline_style.value,
                            media_viewport,
                        )
                        .into_iter()
                        .enumerate()
                        .map(|(declaration_order, declaration)| CascadeCandidate {
                            important: declaration.important,
                            inline: true,
                            specificity: css::Specificity::default(),
                            rule_order: 0,
                            declaration_order,
                            property: declaration.property,
                        }),
                    );
                }
                apply_sorted_candidates(
                    &mut computed,
                    &mut computed_hyphens,
                    &mut computed_text_justify,
                    &mut computed_text_transform_components,
                    InheritedValueBasis {
                        font_size: inherited.font_size,
                        root_font_size,
                        is_root_element,
                        line_height: inherited.line_height,
                        font_weight: inherited.font_weight,
                        italic: inherited.italic,
                        line_break: inherited.line_break,
                        hyphens: inherited_hyphens,
                        text_justify: inherited_text_justify,
                        text_transform: inherited.text_transform,
                        text_transform_components: inherited_text_transform_components,
                        display: if has_element_parent {
                            inherited.display
                        } else {
                            Display::Inline
                        },
                        order: if has_element_parent {
                            inherited.order
                        } else {
                            0
                        },
                        flex_basis: if has_element_parent {
                            inherited.flex_basis
                        } else {
                            FlexBasis::Auto
                        },
                        flex_grow: if has_element_parent {
                            inherited.flex_grow
                        } else {
                            0.0
                        },
                        flex_shrink: if has_element_parent {
                            inherited.flex_shrink
                        } else {
                            1.0
                        },
                        flex_direction: if has_element_parent {
                            inherited.flex_direction
                        } else {
                            FlexDirection::Row
                        },
                        flex_wrap: if has_element_parent {
                            inherited.flex_wrap
                        } else {
                            FlexWrap::NoWrap
                        },
                        align_content: if has_element_parent {
                            inherited.align_content
                        } else {
                            AlignContent::Stretch
                        },
                        justify_content: if has_element_parent {
                            inherited.justify_content
                        } else {
                            JustifyContent::Normal
                        },
                        align_items: if has_element_parent {
                            inherited.align_items
                        } else {
                            AlignItems::Stretch
                        },
                        align_self: if has_element_parent {
                            inherited.align_self
                        } else {
                            AlignSelf::Auto
                        },
                    },
                    &mut candidates,
                    &mut cascade_scratch,
                );
                if let Some(color) = cascade_scratch.background_color {
                    computed.background = color.unwrap_or(computed.color);
                }
                computed.resolve_overflow_axes();
                if let Some(scrollbar_override) =
                    cascade_scratch.scrollbar_style.into_override(node_id)
                {
                    scrollbar_overrides.push(scrollbar_override);
                }
                if let Some(overscroll_override) =
                    cascade_scratch.overscroll_behavior.into_override(node_id)
                {
                    overscroll_overrides.push(overscroll_override);
                }
                computed.user_select = match computed.user_select {
                    UserSelect::Auto if inherited.user_select == UserSelect::None => {
                        UserSelect::None
                    }
                    UserSelect::Auto | UserSelect::Text => UserSelect::Text,
                    UserSelect::None => UserSelect::None,
                };
                if inherited.text_decoration_line != TextDecorationLine::None {
                    computed.text_decoration_line = inherited.text_decoration_line;
                    computed.text_decoration_style = inherited.text_decoration_style;
                    computed.text_decoration_color = inherited.text_decoration_color;
                } else {
                    computed.text_decoration_color = cascade_scratch
                        .text_decoration_color
                        .flatten()
                        .unwrap_or(computed.color);
                }
                computed.border.resolve_current_color(computed.color);
                computed.outline.resolve_current_color(computed.color);
                if let Some(absolute_inset) =
                    computed.resolve_position_offsets(cascade_scratch.position_offsets, node_id)
                {
                    absolute_inset_overrides.push(absolute_inset);
                }
                if is_placeholder_text_control(element) {
                    candidates.clear();
                    resolver.append_candidates(
                        resolver_document,
                        node_id,
                        element,
                        css::SelectorTarget::Placeholder,
                        &mut candidates,
                        &mut selector_scratch,
                    );
                    let mut placeholder = computed;
                    let mut placeholder_text_transform_components =
                        computed_text_transform_components;
                    if !candidates.is_empty() {
                        placeholder.text_decoration_line = TextDecorationLine::None;
                        placeholder.text_decoration_style = TextDecorationStyle::Solid;
                        placeholder.text_decoration_color = placeholder.color;
                        let mut placeholder_scratch = CandidateScratch {
                            inherited_color: placeholder.color,
                            inherited_background: placeholder.background,
                            inherited_background_clip: placeholder.background_clip,
                            ..CandidateScratch::default()
                        };
                        let mut placeholder_hyphens = computed_hyphens;
                        let mut placeholder_text_justify = computed_text_justify;
                        apply_sorted_candidates(
                            &mut placeholder,
                            &mut placeholder_hyphens,
                            &mut placeholder_text_justify,
                            &mut placeholder_text_transform_components,
                            InheritedValueBasis {
                                font_size: computed.font_size,
                                root_font_size,
                                is_root_element,
                                line_height: computed.line_height,
                                font_weight: computed.font_weight,
                                italic: computed.italic,
                                line_break: computed.line_break,
                                hyphens: computed_hyphens,
                                text_justify: computed_text_justify,
                                text_transform: computed.text_transform,
                                text_transform_components: computed_text_transform_components,
                                display: computed.display,
                                order: computed.order,
                                flex_basis: computed.flex_basis,
                                flex_grow: computed.flex_grow,
                                flex_shrink: computed.flex_shrink,
                                flex_direction: computed.flex_direction,
                                flex_wrap: computed.flex_wrap,
                                align_content: computed.align_content,
                                justify_content: computed.justify_content,
                                align_items: computed.align_items,
                                align_self: computed.align_self,
                            },
                            &mut candidates,
                            &mut placeholder_scratch,
                        );
                        if let Some(color) = placeholder_scratch.text_decoration_color {
                            placeholder.text_decoration_color = color.unwrap_or(placeholder.color);
                        }
                        if placeholder.color != computed.color {
                            placeholder_colors.push((node_id, placeholder.color));
                        }
                        if placeholder_text_transform_components
                            != computed_text_transform_components
                        {
                            placeholder_text_transform_overrides
                                .push((node_id, placeholder_text_transform_components));
                        }
                        if candidates.iter().any(|candidate| {
                            matches!(
                                candidate.property,
                                css::Property::TextDecorationLine(_)
                                    | css::Property::TextDecorationStyle(_)
                                    | css::Property::TextDecorationColor(_)
                            )
                        }) && placeholder.text_decoration_line != TextDecorationLine::None
                        {
                            placeholder_decorations.push((
                                node_id,
                                placeholder.text_decoration_line,
                                placeholder.text_decoration_style,
                                placeholder.text_decoration_color,
                            ));
                        }
                    }
                    placeholder_has_case_transform = placeholder_text_transform_components.case()
                        != TextTransformCase::None
                        || placeholder_text_transform_components.has_capitalize();
                }
                computed
            }
        };
        if cjk_line_break_writing_system {
            cjk_line_break_writing_systems.push(node_id);
        }
        if computed_hyphens == Hyphens::None {
            hyphens_none.push(node_id);
        }
        if computed_text_justify != TextJustify::Auto {
            text_justify_overrides.push(TextJustifyOverride {
                node: node_id,
                value: computed_text_justify,
            });
        }
        if hidden {
            computed.display = Display::None;
        }
        if Some(node_id) == root_element {
            root_font_size = computed.font_size;
        }
        styles[node_id.index()] = computed;
        has_lowercase_text_transform |= matches!(node.kind(), NodeKind::Text(_))
            && computed.display != Display::None
            && computed_text_transform_components.case() == TextTransformCase::Lowercase;
        has_capitalize_text_transform |= matches!(node.kind(), NodeKind::Text(_))
            && computed.display != Display::None
            && computed_text_transform_components.has_capitalize();
        let text_uses_turkic_case_mapping = matches!(node.kind(), NodeKind::Text(_))
            && (computed_text_transform_components.case() != TextTransformCase::None
                || computed_text_transform_components.has_capitalize());
        let control_uses_turkic_case_mapping = match node.kind() {
            NodeKind::Element(element) => {
                (is_text_input_element(element)
                    && (computed_text_transform_components.case() != TextTransformCase::None
                        || computed_text_transform_components.has_capitalize()))
                    || (element.tag_name.eq_ignore_ascii_case("textarea")
                        && (computed_text_transform_components.case() != TextTransformCase::None
                            || computed_text_transform_components.has_capitalize()))
                    || (is_placeholder_text_control(element) && placeholder_has_case_transform)
            }
            NodeKind::Document | NodeKind::Text(_) => false,
        };
        if computed.display != Display::None
            && turkic_case_mapping
            && (text_uses_turkic_case_mapping || control_uses_turkic_case_mapping)
        {
            turkic_case_mapping_nodes.push(node_id);
        }
        has_turkic_lowercase_text_transform |= matches!(node.kind(), NodeKind::Text(_))
            && computed.display != Display::None
            && turkic_case_mapping
            && computed_text_transform_components.case() == TextTransformCase::Lowercase;
        if computed_text_transform_components
            != TextTransformComponents::from_legacy(computed.text_transform)
        {
            text_transform_overrides.push(TextTransformOverride {
                node: node_id,
                components: computed_text_transform_components,
            });
        }

        if let Some(next) = node.next_sibling() {
            stack.push(StyleTraversalFrame {
                node_id: next,
                inherited,
                inherited_hyphens,
                inherited_text_justify,
                inherited_text_transform_components,
                inherited_cjk_line_break_writing_system,
                inherited_turkic_case_mapping,
                hidden_by_ancestor,
                parent_summary,
                parent_details_closed,
            });
        }
        if let Some(child) = node.first_child() {
            stack.push(StyleTraversalFrame {
                node_id: child,
                inherited: computed,
                inherited_hyphens: computed_hyphens,
                inherited_text_justify: computed_text_justify,
                inherited_text_transform_components: computed_text_transform_components,
                inherited_cjk_line_break_writing_system: cjk_line_break_writing_system,
                inherited_turkic_case_mapping: turkic_case_mapping,
                hidden_by_ancestor: hidden,
                parent_summary: resolver_document.details_summary(node_id),
                parent_details_closed: resolver_document.details_is_open(node_id) == Some(false),
            });
        }
    }

    absolute_inset_overrides.sort_unstable_by_key(|inset| inset.node.index());
    text_transform_overrides.sort_unstable_by_key(|value| value.node.index());
    turkic_case_mapping_nodes.sort_unstable_by_key(|node| node.index());
    text_justify_overrides.sort_unstable_by_key(|value| value.node.index());
    cjk_line_break_writing_systems.sort_unstable_by_key(|node| node.index());
    hyphens_none.sort_unstable_by_key(|node| node.index());
    sanitize_absolute_positions(
        resolver_document,
        &mut styles,
        &mut absolute_inset_overrides,
    );
    placeholder_colors.sort_unstable_by_key(|(node_id, _)| node_id.index());
    placeholder_decorations.sort_unstable_by_key(|(node_id, ..)| node_id.index());
    placeholder_text_transform_overrides.sort_unstable_by_key(|(node_id, _)| node_id.index());
    scrollbar_overrides.sort_unstable_by_key(|style| style.node.index());
    overscroll_overrides.sort_unstable_by_key(|style| style.node.index());
    StyleTree {
        styles,
        text_transform_overrides,
        turkic_case_mapping_nodes,
        text_justify_overrides,
        cjk_line_break_writing_systems,
        hyphens_none,
        has_lowercase_text_transform,
        has_capitalize_text_transform,
        has_turkic_lowercase_text_transform,
        placeholder_colors,
        placeholder_decorations,
        placeholder_text_transform_overrides,
        scrollbar_overrides,
        overscroll_overrides,
        absolute_inset_overrides,
        focus_target: interaction.focus_target,
    }
}

fn sanitize_absolute_positions(
    document: &Document,
    styles: &mut [ComputedStyle],
    absolute_inset_overrides: &mut Vec<AbsoluteInsetOverride>,
) {
    let mut fixed_subtree = Vec::new();
    for node_id in document.node_ids() {
        let Some(style) = styles.get(node_id.index()).copied() else {
            continue;
        };
        if !matches!(style.position, Position::Absolute | Position::Fixed) {
            continue;
        }

        let is_fixed = style.position == Position::Fixed;
        let uses_bottom = absolute_inset_overrides
            .binary_search_by_key(&node_id.index(), |inset| inset.node.index())
            .ok()
            .and_then(|index| absolute_inset_overrides.get(index))
            .is_some_and(|inset| inset.bottom);
        let supported_shape = matches!(document.node(node_id).map(|node| node.kind()),
            Some(NodeKind::Element(element))
                if supports_absolute_block_tag(&element.tag_name))
            && style.display == Display::Block
            && document
                .node(node_id)
                .and_then(|node| node.parent())
                .is_some_and(|parent_id| {
                    let parent_style = styles[parent_id.index()];
                    if !matches!(parent_style.display, Display::Block | Display::Flex) {
                        return false;
                    }
                    if is_fixed {
                        matches!(document.node(parent_id).map(|node| node.kind()),
                            Some(NodeKind::Element(element))
                                if element.tag_name.eq_ignore_ascii_case("html")
                                    || element.tag_name.eq_ignore_ascii_case("body"))
                    } else {
                        let mut ancestor = Some(parent_id);
                        let mut positioned_ancestor = None;
                        while let Some(ancestor_id) = ancestor {
                            if styles[ancestor_id.index()].position != Position::Static {
                                positioned_ancestor = Some(ancestor_id);
                                break;
                            }
                            ancestor = document.node(ancestor_id).and_then(|node| node.parent());
                        }
                        match positioned_ancestor {
                            Some(ancestor_id) => {
                                ancestor_id == parent_id
                                    && (!uses_bottom
                                        || (parent_style.height.is_some()
                                            && !parent_style.height_auto))
                            }
                            None => matches!(document.node(parent_id).map(|node| node.kind()),
                                Some(NodeKind::Element(element))
                                    if element.tag_name.eq_ignore_ascii_case("html")
                                        || element.tag_name.eq_ignore_ascii_case("body")),
                        }
                    }
                });
        let supported = supported_shape
            && (!is_fixed
                || fixed_subtree_uses_bounded_layout(
                    document,
                    styles,
                    node_id,
                    &mut fixed_subtree,
                ) && fixed_ancestors_use_bounded_layout(document, styles, node_id));

        if !supported {
            if let Some(style) = styles.get_mut(node_id.index()) {
                style.position = Position::Static;
                style.relative_offset_x = 0.0;
                style.relative_offset_y = 0.0;
            }
        }
    }
    absolute_inset_overrides.retain(|inset| {
        styles
            .get(inset.node.index())
            .is_some_and(|style| matches!(style.position, Position::Absolute | Position::Fixed))
    });
}

fn fixed_subtree_uses_bounded_layout(
    document: &Document,
    styles: &[ComputedStyle],
    root: NodeId,
    pending: &mut Vec<NodeId>,
) -> bool {
    pending.clear();
    pending.push(root);
    while let Some(node_id) = pending.pop() {
        let Some(node) = document.node(node_id) else {
            continue;
        };
        let Some(style) = styles.get(node_id.index()).copied() else {
            continue;
        };
        if style.display == Display::None {
            continue;
        }
        if (style.opacity < 1.0 && matches!(style.display, Display::Block | Display::Flex))
            || is_block_scroll_port(style)
        {
            return false;
        }
        let mut child = node.first_child();
        while let Some(child_id) = child {
            pending.push(child_id);
            child = document
                .node(child_id)
                .and_then(|child_node| child_node.next_sibling());
        }
    }
    true
}

fn fixed_ancestors_use_bounded_layout(
    document: &Document,
    styles: &[ComputedStyle],
    root: NodeId,
) -> bool {
    let mut ancestor = document.node(root).and_then(|node| node.parent());
    while let Some(node_id) = ancestor {
        let Some(style) = styles.get(node_id.index()).copied() else {
            return false;
        };
        if (style.opacity < 1.0 && matches!(style.display, Display::Block | Display::Flex))
            || is_block_scroll_port(style)
        {
            return false;
        }
        ancestor = document.node(node_id).and_then(|node| node.parent());
    }
    true
}

fn is_block_scroll_port(style: ComputedStyle) -> bool {
    style.display == Display::Block
        && (matches!(style.overflow_x, Overflow::Auto | Overflow::Scroll)
            || matches!(style.overflow_y, Overflow::Auto | Overflow::Scroll))
}

fn supports_absolute_block_tag(tag_name: &str) -> bool {
    !matches!(
        tag_name,
        "area"
            | "audio"
            | "body"
            | "br"
            | "button"
            | "canvas"
            | "caption"
            | "col"
            | "colgroup"
            | "datalist"
            | "embed"
            | "html"
            | "iframe"
            | "img"
            | "input"
            | "math"
            | "meter"
            | "object"
            | "optgroup"
            | "option"
            | "progress"
            | "select"
            | "source"
            | "svg"
            | "table"
            | "td"
            | "textarea"
            | "th"
            | "tbody"
            | "tfoot"
            | "thead"
            | "track"
            | "tr"
            | "video"
            | "wbr"
    )
}

#[cfg(test)]
fn author_styles(document: &Document) -> (Vec<css::Rule>, usize) {
    author_styles_with_linked_sources(document, &HashMap::new(), None)
}

fn author_styles_with_linked_sources(
    document: &Document,
    linked_sources: &HashMap<NodeId, &str>,
    media_viewport: Option<MediaViewport>,
) -> (Vec<css::Rule>, usize) {
    let mut rules = Vec::new();
    let mut element_count = 0;
    let root = document.root();
    let mut current = document.node(root).and_then(|node| node.first_child());
    while let Some(node_id) = current {
        let next = next_preorder_node(document, node_id, root);
        let Some(node) = document.node(node_id) else {
            current = next;
            continue;
        };
        let NodeKind::Element(element) = node.kind() else {
            current = next;
            continue;
        };
        element_count += 1;
        if element.tag_name.eq_ignore_ascii_case("style") {
            let media_attribute = element
                .attributes
                .iter()
                .find(|attribute| attribute.name.eq_ignore_ascii_case("media"))
                .map(|attribute| attribute.value.as_ref());
            if media::matches_style_element_media(media_attribute, media_viewport) {
                let mut source = String::new();
                let mut source_is_bounded = true;
                for child in document.children(node_id) {
                    if let Some(NodeKind::Text(text)) = document.node(child).map(|node| node.kind())
                    {
                        if source
                            .len()
                            .checked_add(text.len())
                            .is_none_or(|length| length > css::MAX_STYLESHEET_BYTES)
                        {
                            source_is_bounded = false;
                            break;
                        }
                        source.push_str(text);
                    }
                }
                if source_is_bounded {
                    rules.extend(css::parse_stylesheet_for_viewport(
                        &source,
                        rules.len(),
                        media_viewport,
                    ));
                }
            }
        } else if element.tag_name.eq_ignore_ascii_case("link") {
            if let Some(source) = linked_sources.get(&node_id) {
                if media_viewport.is_none_or(|viewport| {
                    let media = element
                        .attributes
                        .iter()
                        .find(|attribute| attribute.name.eq_ignore_ascii_case("media"))
                        .map(|attribute| attribute.value.as_ref());
                    media::matches_link_media(media, viewport)
                }) {
                    rules.extend(css::parse_stylesheet_for_viewport(
                        source,
                        rules.len(),
                        media_viewport,
                    ));
                }
            }
        }
        current = next;
    }
    (rules, element_count)
}

fn next_preorder_node(document: &Document, node_id: NodeId, root: NodeId) -> Option<NodeId> {
    if let Some(child) = document.node(node_id).and_then(|node| node.first_child()) {
        return Some(child);
    }

    let mut current = node_id;
    loop {
        let node = document.node(current)?;
        if let Some(sibling) = node.next_sibling() {
            return Some(sibling);
        }
        let parent = node.parent()?;
        if parent == root {
            return None;
        }
        current = parent;
    }
}

fn validate_linked_stylesheets<'a>(
    document: &Document,
    sources: &'a [LinkedStylesheetSource<'a>],
) -> Result<HashMap<NodeId, &'a str>, LinkedStylesheetError> {
    if sources.len() > MAX_LINKED_STYLESHEET_SOURCES {
        return Err(LinkedStylesheetError::TooManySources);
    }

    let mut total_bytes = 0usize;
    let mut linked_sources = HashMap::with_capacity(sources.len());
    for linked_source in sources {
        total_bytes = total_bytes.saturating_add(linked_source.source.len());
        if total_bytes > MAX_LINKED_STYLESHEET_SOURCE_BYTES {
            return Err(LinkedStylesheetError::SourceBytesExceeded);
        }
        validate_stylesheet_link(document, linked_source.link_node)?;
        if linked_sources
            .insert(linked_source.link_node, linked_source.source)
            .is_some()
        {
            return Err(LinkedStylesheetError::DuplicateLinkNode);
        }
    }

    Ok(linked_sources)
}

fn validate_stylesheet_link(
    document: &Document,
    link_node: NodeId,
) -> Result<(), LinkedStylesheetError> {
    let Some(node) = document.node(link_node) else {
        return Err(LinkedStylesheetError::InvalidLinkNode);
    };
    let NodeKind::Element(link) = node.kind() else {
        return Err(LinkedStylesheetError::InvalidLinkNode);
    };
    if !link.tag_name.eq_ignore_ascii_case("link") {
        return Err(LinkedStylesheetError::InvalidLinkNode);
    }
    if link
        .attributes
        .iter()
        .any(|attribute| attribute.name.eq_ignore_ascii_case("disabled"))
    {
        return Err(LinkedStylesheetError::DisabledLinkNode);
    }
    let relation = link
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case("rel"))
        .map(|attribute| attribute.value.as_ref())
        .unwrap_or("");
    let has_stylesheet_relation = relation
        .split(is_html_ascii_whitespace)
        .any(|token| token.eq_ignore_ascii_case("stylesheet"));
    let has_alternate_relation = relation
        .split(is_html_ascii_whitespace)
        .any(|token| token.eq_ignore_ascii_case("alternate"));
    let has_nonempty_href = link.attributes.iter().any(|attribute| {
        attribute.name.eq_ignore_ascii_case("href") && !attribute.value.is_empty()
    });
    let direct_head_link = node
        .parent()
        .and_then(|head| document.node(head).map(|node| (head, node)))
        .is_some_and(|(_, node)| {
            matches!(node.kind(), NodeKind::Element(element) if element.tag_name.eq_ignore_ascii_case("head"))
                && node.parent()
                    .and_then(|html| document.node(html))
                    .is_some_and(|html| {
                        matches!(html.kind(), NodeKind::Element(element) if element.tag_name.eq_ignore_ascii_case("html"))
                            && html.parent() == Some(document.root())
                    })
        });
    if !has_stylesheet_relation || !has_nonempty_href || !direct_head_link {
        return Err(LinkedStylesheetError::InvalidLinkNode);
    }
    if has_alternate_relation {
        return Err(LinkedStylesheetError::AlternateStylesheetNode);
    }
    let type_hint = link
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case("type"))
        .map(|attribute| attribute.value.as_ref());
    if !supports_stylesheet_type_hint(type_hint) {
        return Err(LinkedStylesheetError::UnsupportedType);
    }

    Ok(())
}

fn supports_stylesheet_type_hint(type_hint: Option<&str>) -> bool {
    type_hint.is_none_or(|type_hint| {
        let media_type = type_hint
            .split(';')
            .next()
            .unwrap_or_default()
            .trim_matches(is_html_ascii_whitespace);
        media_type.eq_ignore_ascii_case("text/css")
    })
}

fn is_html_ascii_whitespace(character: char) -> bool {
    matches!(character, '\t' | '\n' | '\u{000c}' | '\r' | ' ')
}

#[derive(Clone, Copy)]
struct CascadeCandidate {
    important: bool,
    inline: bool,
    specificity: css::Specificity,
    rule_order: usize,
    declaration_order: usize,
    property: css::Property,
}

trait AuthorStyleResolver {
    fn append_candidates(
        &mut self,
        document: &Document,
        node_id: NodeId,
        element: &acro_dom::ElementData,
        target: css::SelectorTarget,
        candidates: &mut Vec<CascadeCandidate>,
        selector_matches: &mut css::SelectorMatchScratch,
    );
}

struct ScanningAuthorStyleResolver<'a>(&'a [css::Rule]);

impl AuthorStyleResolver for ScanningAuthorStyleResolver<'_> {
    fn append_candidates(
        &mut self,
        document: &Document,
        node_id: NodeId,
        _element: &acro_dom::ElementData,
        target: css::SelectorTarget,
        candidates: &mut Vec<CascadeCandidate>,
        selector_matches: &mut css::SelectorMatchScratch,
    ) {
        for rule in self.0 {
            append_matching_rule_candidates(
                rule,
                document,
                node_id,
                target,
                candidates,
                selector_matches,
            );
        }
    }
}

struct IndexedAuthorStyleResolver<'a> {
    rules: &'a [css::Rule],
    index: css::RuleIndex<'a>,
    candidate_rule_ids: Vec<usize>,
}

impl AuthorStyleResolver for IndexedAuthorStyleResolver<'_> {
    fn append_candidates(
        &mut self,
        document: &Document,
        node_id: NodeId,
        element: &acro_dom::ElementData,
        target: css::SelectorTarget,
        candidates: &mut Vec<CascadeCandidate>,
        selector_matches: &mut css::SelectorMatchScratch,
    ) {
        if self
            .index
            .candidate_rules(element, &mut self.candidate_rule_ids)
        {
            for rule_id in self.candidate_rule_ids.iter().copied() {
                if let Some(rule) = self.rules.get(rule_id) {
                    append_matching_rule_candidates(
                        rule,
                        document,
                        node_id,
                        target,
                        candidates,
                        selector_matches,
                    );
                }
            }
        } else {
            for rule in self.rules {
                append_matching_rule_candidates(
                    rule,
                    document,
                    node_id,
                    target,
                    candidates,
                    selector_matches,
                );
            }
        }
    }
}

#[derive(Clone, Copy)]
struct InheritedValueBasis {
    font_size: f32,
    root_font_size: f32,
    is_root_element: bool,
    line_height: LineHeight,
    font_weight: u16,
    italic: bool,
    line_break: LineBreak,
    hyphens: Hyphens,
    text_justify: TextJustify,
    text_transform: TextTransform,
    text_transform_components: TextTransformComponents,
    display: Display,
    order: i32,
    flex_basis: FlexBasis,
    flex_grow: f32,
    flex_shrink: f32,
    flex_direction: FlexDirection,
    flex_wrap: FlexWrap,
    align_content: AlignContent,
    justify_content: JustifyContent,
    align_items: AlignItems,
    align_self: AlignSelf,
}

fn apply_sorted_candidates(
    style: &mut ComputedStyle,
    hyphens: &mut Hyphens,
    text_justify: &mut TextJustify,
    text_transform_components: &mut TextTransformComponents,
    inherited_values: InheritedValueBasis,
    candidates: &mut [CascadeCandidate],
    scratch: &mut CandidateScratch,
) {
    // Same-element font-relative spacing, gaps, tab sizes, border widths and radii use the winning font size.
    candidates.sort_by_key(|candidate| {
        (
            !matches!(
                candidate.property,
                css::Property::FontSize(_) | css::Property::FontSizeInherit
            ),
            candidate.important,
            candidate.inline,
            candidate.specificity,
            candidate.rule_order,
            candidate.declaration_order,
        )
    });
    let mut last_line_height_candidate = None;
    for (index, candidate) in candidates.iter().enumerate() {
        if matches!(
            candidate.property,
            css::Property::LineHeight(_) | css::Property::LineHeightInherit
        ) {
            last_line_height_candidate = Some(index);
            continue;
        }
        apply_property(
            style,
            hyphens,
            text_justify,
            text_transform_components,
            inherited_values,
            candidate.property,
            scratch,
        );
    }
    if let Some(index) = last_line_height_candidate {
        if let Some(value) = candidates[..=index]
            .iter()
            .rev()
            .find_map(|candidate| match candidate.property {
                css::Property::LineHeight(value) => {
                    resolve_line_height(value, style.font_size, inherited_values)
                }
                css::Property::LineHeightInherit => Some(inherited_values.line_height),
                _ => None,
            })
        {
            style.line_height = value;
        }
    }
}

fn resolve_font_size(
    value: css::FontSizeValue,
    font_size_basis: f32,
    root_font_size: f32,
    is_root_element: bool,
) -> Option<f32> {
    let resolved = match value {
        css::FontSizeValue::Length(value) => f64::from(value),
        css::FontSizeValue::Percentage(value) => {
            f64::from(font_size_basis) * f64::from(value) / 100.0
        }
        css::FontSizeValue::Em(value) => f64::from(font_size_basis) * f64::from(value),
        css::FontSizeValue::Rem(value) => {
            let root_font_size = if is_root_element {
                MEDIUM_FONT_SIZE_PX
            } else {
                root_font_size
            };
            f64::from(root_font_size) * f64::from(value)
        }
        css::FontSizeValue::AbsoluteKeyword(keyword) => {
            f64::from(MEDIUM_FONT_SIZE_PX)
                * ABSOLUTE_FONT_SIZE_SCALES[absolute_font_size_keyword_index(keyword)]
        }
        css::FontSizeValue::RelativeKeyword(keyword) => {
            resolve_relative_font_size(keyword, font_size_basis)?
        }
    };
    (resolved.is_finite() && (0.0..=f64::from(f32::MAX)).contains(&resolved))
        .then_some(resolved as f32)
}

fn resolve_spacing_length(
    value: css::SpacingLength,
    font_size: f32,
    inherited_values: InheritedValueBasis,
) -> Option<f32> {
    match value {
        css::SpacingLength::Absolute(value) => Some(value),
        css::SpacingLength::Em(value) => {
            let resolved = f64::from(font_size) * f64::from(value);
            (resolved.is_finite() && resolved.abs() <= f64::from(f32::MAX))
                .then_some(resolved as f32)
        }
        css::SpacingLength::Rem(value) => {
            let root_font_size = if inherited_values.is_root_element {
                font_size
            } else {
                inherited_values.root_font_size
            };
            let resolved = f64::from(root_font_size) * f64::from(value);
            (resolved.is_finite() && resolved.abs() <= f64::from(f32::MAX))
                .then_some(resolved as f32)
        }
    }
}

fn resolve_gap_value(
    value: css::GapValue,
    font_size: f32,
    inherited_values: InheritedValueBasis,
) -> Option<LengthPercentage> {
    match value {
        css::GapValue::Length(value) => Some(LengthPercentage::Length(value)),
        css::GapValue::Percentage(value) => Some(LengthPercentage::Percentage(value)),
        css::GapValue::Em(value) => {
            resolve_spacing_length(css::SpacingLength::Em(value), font_size, inherited_values)
                .map(LengthPercentage::Length)
        }
        css::GapValue::Rem(value) => {
            resolve_spacing_length(css::SpacingLength::Rem(value), font_size, inherited_values)
                .map(LengthPercentage::Length)
        }
        css::GapValue::Calculation(value) => {
            resolve_relative_length_calculation(value, font_size, inherited_values)
                .map(LengthPercentage::Length)
        }
    }
}

fn resolve_relative_length_calculation(
    value: css::RelativeLengthCalculation,
    font_size: f32,
    inherited_values: InheritedValueBasis,
) -> Option<f32> {
    let resolved = resolve_relative_length_calculation_value(value, font_size, inherited_values)?;
    (resolved >= 0.0).then_some(resolved)
}

fn resolve_relative_length_calculation_value(
    value: css::RelativeLengthCalculation,
    font_size: f32,
    inherited_values: InheritedValueBasis,
) -> Option<f32> {
    let root_font_size = if inherited_values.is_root_element {
        font_size
    } else {
        inherited_values.root_font_size
    };
    let resolved = value.absolute_px
        + value.element_font_scale * f64::from(font_size)
        + value.root_font_scale * f64::from(root_font_size);
    (resolved.is_finite() && (f64::from(f32::MIN)..=f64::from(f32::MAX)).contains(&resolved))
        .then_some(resolved as f32)
}

fn resolve_outline_length(
    value: css::OutlineLengthValue,
    allow_negative: bool,
    font_size: f32,
    inherited_values: InheritedValueBasis,
) -> Option<f32> {
    let resolved = match value {
        css::OutlineLengthValue::Absolute(value) => Some(value),
        css::OutlineLengthValue::Em(value) => {
            resolve_spacing_length(css::SpacingLength::Em(value), font_size, inherited_values)
        }
        css::OutlineLengthValue::Rem(value) => {
            resolve_spacing_length(css::SpacingLength::Rem(value), font_size, inherited_values)
        }
        css::OutlineLengthValue::Calculation(value) => {
            resolve_relative_length_calculation_value(value, font_size, inherited_values)
        }
    }?;
    if allow_negative {
        (resolved.abs() <= MAX_OUTLINE_OFFSET_PX).then_some(resolved)
    } else {
        (0.0..=MAX_OUTLINE_WIDTH_PX)
            .contains(&resolved)
            .then_some(resolved)
    }
}

fn resolve_text_indent(
    value: css::TextIndentValue,
    font_size: f32,
    inherited_values: InheritedValueBasis,
) -> Option<(LengthPercentage, f32)> {
    match value.value {
        css::TextIndentLength::Length(value) => Some((LengthPercentage::Length(value), 0.0)),
        css::TextIndentLength::Percentage(value) => {
            Some((LengthPercentage::Percentage(value), 0.0))
        }
        css::TextIndentLength::Em(value) => {
            resolve_spacing_length(css::SpacingLength::Em(value), font_size, inherited_values)
                .map(|value| (LengthPercentage::Length(value), 0.0))
        }
        css::TextIndentLength::Rem(value) => {
            resolve_spacing_length(css::SpacingLength::Rem(value), font_size, inherited_values)
                .map(|value| (LengthPercentage::Length(value), 0.0))
        }
        css::TextIndentLength::Calculation(value) => {
            let length = resolve_relative_length_calculation_value(
                value.length,
                font_size,
                inherited_values,
            )?;
            if !value.percentage.is_finite()
                || !(f64::from(f32::MIN)..=f64::from(f32::MAX)).contains(&value.percentage)
            {
                return None;
            }
            let percentage = value.percentage as f32;
            if value.percentage != 0.0 && percentage == 0.0 {
                return None;
            }
            if percentage == 0.0 {
                Some((LengthPercentage::Length(length), 0.0))
            } else if length == 0.0 {
                Some((LengthPercentage::Percentage(percentage), 0.0))
            } else {
                Some((LengthPercentage::Length(length), percentage))
            }
        }
    }
}

fn resolve_word_spacing(
    value: css::WordSpacingValue,
    font_size: f32,
    inherited_values: InheritedValueBasis,
) -> Option<f32> {
    let resolved = match value {
        css::WordSpacingValue::Normal => 0.0,
        css::WordSpacingValue::Length(value) => {
            resolve_spacing_length(value, font_size, inherited_values)?
        }
        css::WordSpacingValue::Calculation(value) => {
            resolve_relative_length_calculation_value(value, font_size, inherited_values)?
        }
    };
    (resolved.abs() <= MAX_WORD_SPACING_PX).then_some(resolved)
}

fn resolve_letter_spacing(
    value: css::LetterSpacingValue,
    font_size: f32,
    inherited_values: InheritedValueBasis,
) -> Option<f32> {
    let resolved = match value {
        css::LetterSpacingValue::Normal => 0.0,
        css::LetterSpacingValue::Length(value) => {
            resolve_spacing_length(value, font_size, inherited_values)?
        }
        css::LetterSpacingValue::Calculation(value) => {
            resolve_relative_length_calculation_value(value, font_size, inherited_values)?
        }
    };
    (resolved.abs() <= MAX_LETTER_SPACING_PX).then_some(resolved)
}

fn resolve_tab_size(
    value: css::TabSizeValue,
    font_size: f32,
    inherited_values: InheritedValueBasis,
) -> Option<TabSize> {
    match value {
        css::TabSizeValue::Number(value) => TabSize::number(value),
        css::TabSizeValue::Length(value) => TabSize::length(value),
        css::TabSizeValue::Em(value) => {
            resolve_spacing_length(css::SpacingLength::Em(value), font_size, inherited_values)
                .and_then(TabSize::length)
        }
        css::TabSizeValue::Rem(value) => {
            resolve_spacing_length(css::SpacingLength::Rem(value), font_size, inherited_values)
                .and_then(TabSize::length)
        }
        css::TabSizeValue::Calculation(value) => {
            resolve_relative_length_calculation_value(value, font_size, inherited_values)
                .and_then(TabSize::length)
        }
    }
}

fn resolve_radius_component(
    value: css::RadiusComponent,
    font_size: f32,
    inherited_values: InheritedValueBasis,
) -> Option<LengthPercentage> {
    match value {
        css::RadiusComponent::Length(value) => Some(LengthPercentage::Length(value)),
        css::RadiusComponent::Percentage(value) => Some(LengthPercentage::Percentage(value)),
        css::RadiusComponent::Em(value) => {
            resolve_spacing_length(css::SpacingLength::Em(value), font_size, inherited_values)
                .map(LengthPercentage::Length)
        }
        css::RadiusComponent::Rem(value) => {
            resolve_spacing_length(css::SpacingLength::Rem(value), font_size, inherited_values)
                .map(LengthPercentage::Length)
        }
        css::RadiusComponent::Calculation(value) => {
            resolve_relative_length_calculation(value, font_size, inherited_values)
                .map(LengthPercentage::Length)
        }
    }
}

fn resolve_radius_pair(
    value: css::RadiusPairValue,
    font_size: f32,
    inherited_values: InheritedValueBasis,
) -> Option<RadiusPair> {
    Some(RadiusPair::new(
        resolve_radius_component(value.horizontal, font_size, inherited_values)?,
        resolve_radius_component(value.vertical, font_size, inherited_values)?,
    ))
}

fn resolve_border_radii(
    values: [css::RadiusPairValue; 4],
    font_size: f32,
    inherited_values: InheritedValueBasis,
) -> Option<[RadiusPair; 4]> {
    Some([
        resolve_radius_pair(values[0], font_size, inherited_values)?,
        resolve_radius_pair(values[1], font_size, inherited_values)?,
        resolve_radius_pair(values[2], font_size, inherited_values)?,
        resolve_radius_pair(values[3], font_size, inherited_values)?,
    ])
}

fn absolute_font_size_keyword_index(keyword: css::AbsoluteFontSizeKeyword) -> usize {
    match keyword {
        css::AbsoluteFontSizeKeyword::XxSmall => 0,
        css::AbsoluteFontSizeKeyword::XSmall => 1,
        css::AbsoluteFontSizeKeyword::Small => 2,
        css::AbsoluteFontSizeKeyword::Medium => 3,
        css::AbsoluteFontSizeKeyword::Large => 4,
        css::AbsoluteFontSizeKeyword::XLarge => 5,
        css::AbsoluteFontSizeKeyword::XxLarge => 6,
    }
}

fn resolve_relative_font_size(
    keyword: css::RelativeFontSizeKeyword,
    font_size_basis: f32,
) -> Option<f64> {
    let parent_size = f64::from(font_size_basis);
    let first_index = 0;
    let last_index = ABSOLUTE_FONT_SIZE_SCALES.len() - 1;
    let first_size = f64::from(MEDIUM_FONT_SIZE_PX) * ABSOLUTE_FONT_SIZE_SCALES[first_index];
    let last_size = f64::from(MEDIUM_FONT_SIZE_PX) * ABSOLUTE_FONT_SIZE_SCALES[last_index];
    let closest_index = if parent_size <= first_size {
        first_index
    } else if parent_size >= last_size {
        last_index
    } else {
        let mut closest_index = first_index;
        let mut closest_distance = (parent_size - first_size).abs();

        for (index, scale) in ABSOLUTE_FONT_SIZE_SCALES
            .iter()
            .copied()
            .enumerate()
            .skip(1)
        {
            let size = f64::from(MEDIUM_FONT_SIZE_PX) * scale;
            let distance = (parent_size - size).abs();
            if distance < closest_distance {
                closest_index = index;
                closest_distance = distance;
            }
        }
        closest_index
    };

    let base_size = f64::from(MEDIUM_FONT_SIZE_PX);
    match keyword {
        css::RelativeFontSizeKeyword::Larger
            if closest_index + 1 < ABSOLUTE_FONT_SIZE_SCALES.len() =>
        {
            Some(base_size * ABSOLUTE_FONT_SIZE_SCALES[closest_index + 1])
        }
        css::RelativeFontSizeKeyword::Larger => {
            let last = ABSOLUTE_FONT_SIZE_SCALES.len() - 1;
            Some(
                parent_size * ABSOLUTE_FONT_SIZE_SCALES[last] / ABSOLUTE_FONT_SIZE_SCALES[last - 1],
            )
        }
        css::RelativeFontSizeKeyword::Smaller if closest_index > 0 => {
            Some(base_size * ABSOLUTE_FONT_SIZE_SCALES[closest_index - 1])
        }
        css::RelativeFontSizeKeyword::Smaller => {
            Some(parent_size * ABSOLUTE_FONT_SIZE_SCALES[0] / ABSOLUTE_FONT_SIZE_SCALES[1])
        }
    }
}

fn resolve_font_weight(value: css::FontWeightValue, inherited_weight: u16) -> u16 {
    use css::FontWeightValue;
    match value {
        FontWeightValue::Number(weight) => weight,
        FontWeightValue::Bolder => match inherited_weight {
            100 | 200 | 300 => 400,
            400 | 500 => 700,
            600 | 700 | 800 | 900 => 900,
            _ => inherited_weight,
        },
        FontWeightValue::Lighter => match inherited_weight {
            100 | 200 | 300 | 400 | 500 => 100,
            600 | 700 => 400,
            800 | 900 => 700,
            _ => inherited_weight,
        },
    }
}

fn resolve_line_height(
    value: css::LineHeightValue,
    font_size: f32,
    inherited_values: InheritedValueBasis,
) -> Option<LineHeight> {
    match value {
        css::LineHeightValue::Normal => Some(LineHeight::Normal),
        css::LineHeightValue::Number(value) => Some(LineHeight::Number(value)),
        css::LineHeightValue::Length(value) => Some(LineHeight::Length(value)),
        css::LineHeightValue::Percentage(value) => {
            resolve_relative_line_height(f64::from(font_size) * f64::from(value) / 100.0)
        }
        css::LineHeightValue::Em(value) => {
            resolve_relative_line_height(f64::from(font_size) * f64::from(value))
        }
        css::LineHeightValue::Rem(value) => {
            let root_font_size = if inherited_values.is_root_element {
                font_size
            } else {
                inherited_values.root_font_size
            };
            resolve_relative_line_height(f64::from(root_font_size) * f64::from(value))
        }
        css::LineHeightValue::Calculation(value) => {
            let root_font_size = if inherited_values.is_root_element {
                font_size
            } else {
                inherited_values.root_font_size
            };
            resolve_relative_line_height(
                value.absolute_px
                    + value.element_font_scale * f64::from(font_size)
                    + value.root_font_scale * f64::from(root_font_size),
            )
        }
    }
}

fn resolve_relative_line_height(value: f64) -> Option<LineHeight> {
    (value.is_finite() && (0.0..=f64::from(f32::MAX)).contains(&value))
        .then_some(LineHeight::Length(value as f32))
}

fn append_matching_rule_candidates(
    rule: &css::Rule,
    document: &Document,
    node_id: NodeId,
    target: css::SelectorTarget,
    candidates: &mut Vec<CascadeCandidate>,
    selector_scratch: &mut css::SelectorMatchScratch,
) {
    let specificity = rule
        .selectors
        .iter()
        .filter(|selector| selector.target() == target)
        .filter(|selector| selector.matches(document, node_id, selector_scratch))
        .map(css::Selector::specificity)
        .max();
    let Some(specificity) = specificity else {
        return;
    };
    candidates.extend(rule.declarations.iter().copied().enumerate().filter_map(
        |(declaration_order, declaration)| {
            (target != css::SelectorTarget::Placeholder
                || matches!(
                    declaration.property,
                    css::Property::Color(_)
                        | css::Property::ColorCurrentColor
                        | css::Property::ColorInherit
                        | css::Property::TextTransform(_)
                        | css::Property::TextTransformComponents(_)
                        | css::Property::TextTransformInherit
                        | css::Property::TextDecorationLine(_)
                        | css::Property::TextDecorationStyle(_)
                        | css::Property::TextDecorationColor(_)
                ))
            .then_some(CascadeCandidate {
                important: declaration.important,
                inline: false,
                specificity,
                rule_order: rule.source_order,
                declaration_order,
                property: declaration.property,
            })
        },
    ));
}

fn apply_property(
    style: &mut ComputedStyle,
    hyphens: &mut Hyphens,
    text_justify: &mut TextJustify,
    text_transform_components: &mut TextTransformComponents,
    inherited_values: InheritedValueBasis,
    property: css::Property,
    scratch: &mut CandidateScratch,
) {
    use css::Property;
    match property {
        Property::Color(value) => style.color = value,
        Property::ColorCurrentColor => style.color = scratch.inherited_color,
        Property::ColorInherit => style.color = scratch.inherited_color,
        Property::Opacity(value) => style.opacity = value,
        Property::CaretColor(value) => style.caret_color = value,
        Property::BackgroundColor(value) => scratch.background_color = Some(value),
        Property::BackgroundColorInherit => {
            scratch.background_color = Some(Some(scratch.inherited_background));
        }
        Property::BackgroundShorthand(value) => {
            scratch.background_color = Some(value);
            style.background_clip = BackgroundClip::BorderBox;
        }
        Property::BackgroundShorthandInherit => {
            scratch.background_color = Some(Some(scratch.inherited_background));
            style.background_clip = scratch.inherited_background_clip;
        }
        Property::BackgroundClip(value) => style.background_clip = value,
        Property::BackgroundClipInherit => {
            style.background_clip = scratch.inherited_background_clip;
        }
        Property::TextDecorationLine(value) => style.text_decoration_line = value,
        Property::TextDecorationStyle(value) => style.text_decoration_style = value,
        Property::TextDecorationColor(value) => scratch.text_decoration_color = Some(value),
        Property::OutlineShorthand(value) => {
            if let Some(width) =
                resolve_outline_length(value.width, false, style.font_size, inherited_values)
            {
                style.outline.width = width;
                style.outline.style = value.style;
                style.outline.set_color(value.color);
            }
        }
        Property::OutlineInherit => {
            let offset = style.outline.offset;
            style.outline = scratch.inherited_outline;
            style.outline.offset = offset;
        }
        Property::OutlineColor(value) => style.outline.set_color(value),
        Property::OutlineColorInherit => {
            style.outline.color = scratch.inherited_outline.color;
            style.outline.color_is_current = scratch.inherited_outline.color_is_current;
        }
        Property::OutlineStyle(value) => style.outline.style = value,
        Property::OutlineStyleInherit => style.outline.style = scratch.inherited_outline.style,
        Property::OutlineWidth(value) => {
            if let Some(width) =
                resolve_outline_length(value, false, style.font_size, inherited_values)
            {
                style.outline.width = width;
            }
        }
        Property::OutlineWidthInherit => style.outline.width = scratch.inherited_outline.width,
        Property::OutlineOffset(value) => {
            if let Some(offset) =
                resolve_outline_length(value, true, style.font_size, inherited_values)
            {
                style.outline.offset = offset;
            }
        }
        Property::OutlineOffsetInherit => style.outline.offset = scratch.inherited_outline.offset,
        Property::BorderInherit => style.border.inherit_all(scratch.inherited_border),
        Property::BorderTopInherit => style.border.inherit_side(0, scratch.inherited_border),
        Property::BorderRightInherit => style.border.inherit_side(1, scratch.inherited_border),
        Property::BorderBottomInherit => style.border.inherit_side(2, scratch.inherited_border),
        Property::BorderLeftInherit => style.border.inherit_side(3, scratch.inherited_border),
        Property::BorderColor(values) => style.border.set_colors(values),
        Property::BorderColorInherit => style.border.set_colors(
            scratch
                .inherited_border
                .map_or([None; 4], |border| border.colors.map(Some)),
        ),
        Property::BorderTopColor(value) => style.border.set_color(0, value),
        Property::BorderTopColorInherit => {
            style
                .border
                .set_color(0, scratch.inherited_border.map(|border| border.colors[0]));
        }
        Property::BorderRightColor(value) => style.border.set_color(1, value),
        Property::BorderRightColorInherit => {
            style
                .border
                .set_color(1, scratch.inherited_border.map(|border| border.colors[1]));
        }
        Property::BorderBottomColor(value) => style.border.set_color(2, value),
        Property::BorderBottomColorInherit => {
            style
                .border
                .set_color(2, scratch.inherited_border.map(|border| border.colors[2]));
        }
        Property::BorderLeftColor(value) => style.border.set_color(3, value),
        Property::BorderLeftColorInherit => {
            style
                .border
                .set_color(3, scratch.inherited_border.map(|border| border.colors[3]));
        }
        Property::BorderStylesInherit => {
            style.border.styles = scratch
                .inherited_border
                .map_or([BorderStyle::None; 4], |border| border.styles);
        }
        Property::BorderStyles(value) => style.border.styles = value,
        Property::BorderTopStyleInherit => {
            style.border.styles[0] = scratch
                .inherited_border
                .map_or(BorderStyle::None, |border| border.styles[0]);
        }
        Property::BorderTopStyle(value) => style.border.styles[0] = value,
        Property::BorderRightStyleInherit => {
            style.border.styles[1] = scratch
                .inherited_border
                .map_or(BorderStyle::None, |border| border.styles[1]);
        }
        Property::BorderRightStyle(value) => style.border.styles[1] = value,
        Property::BorderBottomStyleInherit => {
            style.border.styles[2] = scratch
                .inherited_border
                .map_or(BorderStyle::None, |border| border.styles[2]);
        }
        Property::BorderBottomStyle(value) => style.border.styles[2] = value,
        Property::BorderLeftStyleInherit => {
            style.border.styles[3] = scratch
                .inherited_border
                .map_or(BorderStyle::None, |border| border.styles[3]);
        }
        Property::BorderLeftStyle(value) => style.border.styles[3] = value,
        Property::BorderWidthsInherit => {
            style.border.widths = scratch
                .inherited_border
                .map_or([3.0; 4], |border| border.used_widths());
        }
        Property::BorderWidths(value) => style.border.widths = value,
        Property::BorderTopWidthInherit => {
            style.border.widths[0] = scratch
                .inherited_border
                .map_or(3.0, |border| border.used_widths()[0]);
        }
        Property::BorderTopWidth(value) => {
            if let Some(value) = resolve_spacing_length(value, style.font_size, inherited_values) {
                style.border.widths[0] = value;
            }
        }
        Property::BorderRightWidthInherit => {
            style.border.widths[1] = scratch
                .inherited_border
                .map_or(3.0, |border| border.used_widths()[1]);
        }
        Property::BorderRightWidth(value) => {
            if let Some(value) = resolve_spacing_length(value, style.font_size, inherited_values) {
                style.border.widths[1] = value;
            }
        }
        Property::BorderBottomWidthInherit => {
            style.border.widths[2] = scratch
                .inherited_border
                .map_or(3.0, |border| border.used_widths()[2]);
        }
        Property::BorderBottomWidth(value) => {
            if let Some(value) = resolve_spacing_length(value, style.font_size, inherited_values) {
                style.border.widths[2] = value;
            }
        }
        Property::BorderLeftWidthInherit => {
            style.border.widths[3] = scratch
                .inherited_border
                .map_or(3.0, |border| border.used_widths()[3]);
        }
        Property::BorderLeftWidth(value) => {
            if let Some(value) = resolve_spacing_length(value, style.font_size, inherited_values) {
                style.border.widths[3] = value;
            }
        }
        Property::BorderRadiusInherit => {
            style.border_radii = scratch
                .inherited_border_radii
                .unwrap_or([RadiusPair::ZERO; 4]);
        }
        Property::BorderTopLeftRadiusInherit => {
            style.border_radii[0] = scratch
                .inherited_border_radii
                .map_or(RadiusPair::ZERO, |radii| radii[0]);
        }
        Property::BorderTopRightRadiusInherit => {
            style.border_radii[1] = scratch
                .inherited_border_radii
                .map_or(RadiusPair::ZERO, |radii| radii[1]);
        }
        Property::BorderBottomRightRadiusInherit => {
            style.border_radii[2] = scratch
                .inherited_border_radii
                .map_or(RadiusPair::ZERO, |radii| radii[2]);
        }
        Property::BorderBottomLeftRadiusInherit => {
            style.border_radii[3] = scratch
                .inherited_border_radii
                .map_or(RadiusPair::ZERO, |radii| radii[3]);
        }
        Property::BorderRadius(value) => {
            if let Some(value) = resolve_border_radii(value, style.font_size, inherited_values) {
                style.border_radii = value;
            }
        }
        Property::BorderTopLeftRadius(value) => {
            if let Some(value) = resolve_radius_pair(value, style.font_size, inherited_values) {
                style.border_radii[0] = value;
            }
        }
        Property::BorderTopRightRadius(value) => {
            if let Some(value) = resolve_radius_pair(value, style.font_size, inherited_values) {
                style.border_radii[1] = value;
            }
        }
        Property::BorderBottomRightRadius(value) => {
            if let Some(value) = resolve_radius_pair(value, style.font_size, inherited_values) {
                style.border_radii[2] = value;
            }
        }
        Property::BorderBottomLeftRadius(value) => {
            if let Some(value) = resolve_radius_pair(value, style.font_size, inherited_values) {
                style.border_radii[3] = value;
            }
        }
        Property::Display(value) => style.display = value,
        Property::DisplayInherit => style.display = inherited_values.display,
        Property::FlexDirection(value) => style.flex_direction = value,
        Property::FlexDirectionInherit => {
            style.flex_direction = inherited_values.flex_direction;
        }
        Property::FlexWrap(value) => style.flex_wrap = value,
        Property::FlexWrapInherit => style.flex_wrap = inherited_values.flex_wrap,
        Property::Order(value) => style.order = value,
        Property::OrderInherit => style.order = inherited_values.order,
        Property::FlexBasisInherit => style.flex_basis = inherited_values.flex_basis,
        Property::FlexGrowInherit => style.flex_grow = inherited_values.flex_grow,
        Property::FlexShrinkInherit => style.flex_shrink = inherited_values.flex_shrink,
        Property::FlexFlow { direction, wrap } => {
            style.flex_direction = direction;
            style.flex_wrap = wrap;
        }
        Property::FlexFlowInherit => {
            style.flex_direction = inherited_values.flex_direction;
            style.flex_wrap = inherited_values.flex_wrap;
        }
        Property::FlexShorthand {
            grow,
            shrink,
            basis,
        } => {
            style.flex_grow = grow;
            style.flex_shrink = shrink;
            style.flex_basis = basis;
        }
        Property::FlexShorthandInherit => {
            style.flex_grow = inherited_values.flex_grow;
            style.flex_shrink = inherited_values.flex_shrink;
            style.flex_basis = inherited_values.flex_basis;
        }
        Property::FlexBasis(value) => style.flex_basis = value,
        Property::FlexGrow(value) => style.flex_grow = value,
        Property::FlexShrink(value) => style.flex_shrink = value,
        Property::Visibility(value) => style.visibility = value,
        Property::PointerEvents(value) => style.pointer_events = value,
        Property::UserSelect(value) => style.user_select = value,
        Property::Overflow { x, y } => {
            style.overflow_x = x;
            style.overflow_y = y;
        }
        Property::OverflowX(value) => style.overflow_x = value,
        Property::OverflowY(value) => style.overflow_y = value,
        Property::OverscrollBehavior { x, y } => {
            scratch.overscroll_behavior.x = Some(x);
            scratch.overscroll_behavior.y = Some(y);
        }
        Property::OverscrollBehaviorX(value) => scratch.overscroll_behavior.x = Some(value),
        Property::OverscrollBehaviorY(value) => scratch.overscroll_behavior.y = Some(value),
        Property::ScrollbarWidth(value) => scratch.scrollbar_style.width = Some(value),
        Property::ScrollbarColor(value) => scratch.scrollbar_style.color = Some(value),
        Property::JustifyContent(value) => style.justify_content = value,
        Property::JustifyContentInherit => style.justify_content = inherited_values.justify_content,
        Property::AlignContent(value) => style.align_content = value,
        Property::AlignContentInherit => style.align_content = inherited_values.align_content,
        Property::AlignItems(value) => style.align_items = value,
        Property::AlignItemsInherit => style.align_items = inherited_values.align_items,
        Property::AlignSelf(value) => style.align_self = value,
        Property::AlignSelfInherit => style.align_self = inherited_values.align_self,
        Property::GapShorthand(row, column) => {
            if let (Some(row), Some(column)) = (
                resolve_gap_value(row, style.font_size, inherited_values),
                resolve_gap_value(column, style.font_size, inherited_values),
            ) {
                style.row_gap = row;
                style.column_gap = column;
            }
        }
        Property::RowGap(value) => {
            if let Some(value) = resolve_gap_value(value, style.font_size, inherited_values) {
                style.row_gap = value;
            }
        }
        Property::ColumnGap(value) => {
            if let Some(value) = resolve_gap_value(value, style.font_size, inherited_values) {
                style.column_gap = value;
            }
        }
        Property::Cursor(value) => style.cursor = value,
        Property::BoxSizing(value) => style.box_sizing = value,
        Property::ObjectFit(value) => style.object_fit = value,
        Property::ObjectPosition(value) => style.object_position = value,
        Property::TextAlign(value) => {
            style.text_align = value;
            style.text_align_last = TextAlignLast::Auto;
        }
        Property::TextAlignJustifyAll => {
            style.text_align = TextAlign::Justify;
            style.text_align_last = TextAlignLast::Justify;
        }
        Property::TextAlignLast(value) => style.text_align_last = value,
        Property::TextIndent(value) => {
            if let Some((text_indent, percentage_component)) =
                resolve_text_indent(value, style.font_size, inherited_values)
            {
                style.text_indent = text_indent;
                style.text_indent_percentage_component = percentage_component;
                style.text_indent_each_line = value.each_line;
                style.text_indent_hanging = value.hanging;
            }
        }
        Property::WordSpacing(value) => {
            if let Some(value) = resolve_word_spacing(value, style.font_size, inherited_values) {
                style.word_spacing = value;
            }
        }
        Property::LetterSpacing(value) => {
            if let Some(value) = resolve_letter_spacing(value, style.font_size, inherited_values) {
                style.letter_spacing = value;
            }
        }
        Property::WhiteSpace(value) => style.white_space = value,
        Property::TextTransform(value) => {
            style.text_transform = value;
            *text_transform_components = TextTransformComponents::from_legacy(value);
        }
        Property::TextTransformComponents(value) => {
            style.text_transform = value.legacy_projection();
            *text_transform_components = value;
        }
        Property::TextTransformInherit => {
            style.text_transform = inherited_values.text_transform;
            *text_transform_components = inherited_values.text_transform_components;
        }
        Property::TabSize(value) => {
            if let Some(value) = resolve_tab_size(value, style.font_size, inherited_values) {
                style.tab_size = value;
            }
        }
        Property::OverflowWrap(value) => style.overflow_wrap = value,
        Property::WordBreak(value) => style.word_break = value,
        Property::LineBreak(value) => style.line_break = value,
        Property::LineBreakInherit => style.line_break = inherited_values.line_break,
        Property::Hyphens(value) => *hyphens = value,
        Property::HyphensInherit => *hyphens = inherited_values.hyphens,
        Property::TextJustify(value) => *text_justify = value,
        Property::TextJustifyInherit => *text_justify = inherited_values.text_justify,
        Property::VerticalAlign(value) => style.vertical_align = value,
        Property::Position(value) => style.position = value,
        Property::Left(value) => {
            scratch.position_offsets.left = value.map(PositionOffsetValue::Length)
        }
        Property::Right(value) => {
            scratch.position_offsets.right = value.map(PositionOffsetValue::Length)
        }
        Property::Top(value) => {
            scratch.position_offsets.top = value.map(PositionOffsetValue::Length)
        }
        Property::Bottom(value) => {
            scratch.position_offsets.bottom = value.map(PositionOffsetValue::Length)
        }
        Property::LeftPercentage(value) => {
            scratch.position_offsets.left = Some(PositionOffsetValue::Percentage(value))
        }
        Property::RightPercentage(value) => {
            scratch.position_offsets.right = Some(PositionOffsetValue::Percentage(value))
        }
        Property::TopPercentage(value) => {
            scratch.position_offsets.top = Some(PositionOffsetValue::Percentage(value))
        }
        Property::BottomPercentage(value) => {
            scratch.position_offsets.bottom = Some(PositionOffsetValue::Percentage(value))
        }
        Property::FontSize(value) => {
            if let Some(value) = resolve_font_size(
                value,
                inherited_values.font_size,
                inherited_values.root_font_size,
                inherited_values.is_root_element,
            ) {
                style.font_size = value;
            }
        }
        Property::FontSizeInherit => style.font_size = inherited_values.font_size,
        Property::LineHeight(_) | Property::LineHeightInherit => {
            unreachable!("line-height resolves after font-size candidates")
        }
        Property::FontWeight(value) => {
            style.font_weight = resolve_font_weight(value, inherited_values.font_weight)
        }
        Property::FontWeightInherit => style.font_weight = inherited_values.font_weight,
        Property::Italic(value) => style.italic = value,
        Property::ItalicInherit => style.italic = inherited_values.italic,
        Property::Width(value) => {
            style.width = value;
            style.width_auto = value.is_none();
        }
        Property::Height(value) => {
            style.height = value;
            style.height_auto = value.is_none();
        }
        Property::MinWidth(value) => style.min_width = value,
        Property::MaxWidth(value) => style.max_width = value,
        Property::MinHeight(value) => style.min_height = value,
        Property::MaxHeight(value) => style.max_height = value,
        Property::MarginTop(value) => {
            if let Some(value) = resolve_spacing_length(value, style.font_size, inherited_values) {
                style.margin_top = value;
            }
        }
        Property::MarginRight(value) => {
            if let Some(value) = resolve_spacing_length(value, style.font_size, inherited_values) {
                style.margin_right = value;
            }
        }
        Property::MarginBottom(value) => {
            if let Some(value) = resolve_spacing_length(value, style.font_size, inherited_values) {
                style.margin_bottom = value;
            }
        }
        Property::MarginLeft(value) => {
            if let Some(value) = resolve_spacing_length(value, style.font_size, inherited_values) {
                style.margin_left = value;
            }
        }
        Property::PaddingTop(value) => {
            if let Some(value) = resolve_spacing_length(value, style.font_size, inherited_values) {
                style.padding_top = value;
            }
        }
        Property::PaddingRight(value) => {
            if let Some(value) = resolve_spacing_length(value, style.font_size, inherited_values) {
                style.padding_right = value;
            }
        }
        Property::PaddingBottom(value) => {
            if let Some(value) = resolve_spacing_length(value, style.font_size, inherited_values) {
                style.padding_bottom = value;
            }
        }
        Property::PaddingLeft(value) => {
            if let Some(value) = resolve_spacing_length(value, style.font_size, inherited_values) {
                style.padding_left = value;
            }
        }
    }
}

#[derive(Default)]
struct PositionOffsetScratch {
    left: Option<PositionOffsetValue>,
    right: Option<PositionOffsetValue>,
    top: Option<PositionOffsetValue>,
    bottom: Option<PositionOffsetValue>,
}

#[derive(Clone, Copy)]
enum PositionOffsetValue {
    Length(f32),
    Percentage(f32),
}

impl PositionOffsetValue {
    fn as_length(self) -> Option<f32> {
        match self {
            Self::Length(value) => Some(value),
            Self::Percentage(_) => None,
        }
    }

    fn value(self) -> f32 {
        match self {
            Self::Length(value) | Self::Percentage(value) => value,
        }
    }

    fn is_percentage(self) -> bool {
        matches!(self, Self::Percentage(_))
    }
}

#[derive(Default)]
struct ScrollbarStyleScratch {
    width: Option<ScrollbarWidthValue>,
    color: Option<ScrollbarColorValue>,
}

#[derive(Default)]
struct OverscrollBehaviorScratch {
    x: Option<OverscrollBehaviorValue>,
    y: Option<OverscrollBehaviorValue>,
}

impl OverscrollBehaviorScratch {
    fn into_override(self, node: NodeId) -> Option<OverscrollBehaviorOverride> {
        let x = self.x.filter(|value| {
            !matches!(
                value,
                OverscrollBehaviorValue::Value(OverscrollBehavior::Auto)
            )
        });
        let y = self.y.filter(|value| {
            !matches!(
                value,
                OverscrollBehaviorValue::Value(OverscrollBehavior::Auto)
            )
        });
        (x.is_some() || y.is_some()).then_some(OverscrollBehaviorOverride { node, x, y })
    }
}

impl ScrollbarStyleScratch {
    fn into_override(self, node: NodeId) -> Option<ScrollbarStyleOverride> {
        let width = self
            .width
            .filter(|width| !matches!(width, ScrollbarWidthValue::Value(ScrollbarWidth::Auto)));
        let color = self
            .color
            .filter(|color| !matches!(color, ScrollbarColorValue::Inherit));
        (width.is_some() || color.is_some()).then_some(ScrollbarStyleOverride {
            node,
            width,
            color,
        })
    }
}

#[derive(Default)]
struct CandidateScratch {
    inherited_color: Color,
    inherited_background: Color,
    inherited_background_clip: BackgroundClip,
    inherited_outline: Outline,
    inherited_border: Option<Border>,
    inherited_border_radii: Option<[RadiusPair; 4]>,
    position_offsets: PositionOffsetScratch,
    // The outer option marks a winning declaration; inner None means currentColor.
    text_decoration_color: Option<Option<Color>>,
    background_color: Option<Option<Color>>,
    scrollbar_style: ScrollbarStyleScratch,
    overscroll_behavior: OverscrollBehaviorScratch,
}

impl ComputedStyle {
    /// Resolves `text-indent` against the block container's content inline size.
    #[must_use]
    pub fn resolve_text_indent(&self, basis: f32) -> Option<f32> {
        let length_percentage = self.text_indent.resolve(basis)?;
        let additional_percentage =
            LengthPercentage::Percentage(self.text_indent_percentage_component).resolve(basis)?;
        let resolved = f64::from(length_percentage) + f64::from(additional_percentage);
        (resolved.is_finite() && (f64::from(f32::MIN)..=f64::from(f32::MAX)).contains(&resolved))
            .then_some(resolved as f32)
    }

    fn resolve_overflow_axes(&mut self) {
        let overflow_x = self.overflow_x;
        let overflow_y = self.overflow_y;
        self.overflow_x = computed_overflow_axis(overflow_x, overflow_y);
        self.overflow_y = computed_overflow_axis(overflow_y, overflow_x);
    }

    fn resolve_position_offsets(
        &mut self,
        offsets: PositionOffsetScratch,
        node: NodeId,
    ) -> Option<AbsoluteInsetOverride> {
        if self.position == Position::Relative {
            // Direction is not implemented yet, so relative horizontal offsets use LTR precedence.
            self.relative_offset_x = offsets
                .left
                .and_then(PositionOffsetValue::as_length)
                .unwrap_or_else(|| {
                    -offsets
                        .right
                        .and_then(PositionOffsetValue::as_length)
                        .unwrap_or(0.0)
                });
            self.relative_offset_y = offsets
                .top
                .and_then(PositionOffsetValue::as_length)
                .unwrap_or_else(|| {
                    -offsets
                        .bottom
                        .and_then(PositionOffsetValue::as_length)
                        .unwrap_or(0.0)
                });
            None
        } else if matches!(self.position, Position::Absolute | Position::Fixed) {
            let supports_percentages = self.position == Position::Fixed;
            let usable = |offset: Option<PositionOffsetValue>| {
                offset.filter(|offset| supports_percentages || !offset.is_percentage())
            };
            let left = usable(offsets.left);
            let right = usable(offsets.right);
            let top = usable(offsets.top);
            let bottom = usable(offsets.bottom);
            let horizontal = match (left, right) {
                (Some(left), Some(right))
                    if left.value().is_finite() && right.value().is_finite() =>
                {
                    Some((left, false))
                }
                (Some(left), None) => Some((left, false)),
                (None, Some(right)) => Some((right, true)),
                _ => None,
            };
            let vertical = match (top, bottom) {
                (Some(top), Some(bottom))
                    if top.value().is_finite() && bottom.value().is_finite() =>
                {
                    Some((top, false))
                }
                (Some(top), None) => Some((top, false)),
                (None, Some(bottom)) => Some((bottom, true)),
                _ => None,
            };
            let supported = horizontal.is_some_and(|(value, _)| value.value().is_finite())
                && vertical.is_some_and(|(value, _)| value.value().is_finite())
                && matches!(self.width, Some(LengthPercentage::Length(width)) if width.is_finite() && width >= 0.0)
                && !self.width_auto
                && self
                    .height
                    .is_some_and(|height| height.is_finite() && height >= 0.0)
                && !self.height_auto
                && self.display == Display::Block
                && self.margin_left == 0.0
                && self.margin_right == 0.0
                && self.margin_top == 0.0
                && self.margin_bottom == 0.0
                && self.min_width == LengthPercentage::Length(0.0)
                && self.max_width.is_none()
                && self.min_height == 0.0
                && self.max_height.is_none();
            if supported {
                let (horizontal_offset, right) = horizontal.expect("supported horizontal inset");
                let (vertical_offset, bottom) = vertical.expect("supported vertical inset");
                let horizontal_percentage = horizontal_offset.is_percentage();
                let vertical_percentage = vertical_offset.is_percentage();
                self.relative_offset_x = horizontal_offset.value();
                self.relative_offset_y = vertical_offset.value();
                (right || bottom || horizontal_percentage || vertical_percentage).then_some(
                    AbsoluteInsetOverride {
                        node,
                        right,
                        bottom,
                        horizontal_percentage,
                        vertical_percentage,
                    },
                )
            } else {
                self.position = Position::Static;
                self.relative_offset_x = 0.0;
                self.relative_offset_y = 0.0;
                None
            }
        } else {
            self.relative_offset_x = 0.0;
            self.relative_offset_y = 0.0;
            None
        }
    }
}

fn computed_overflow_axis(value: Overflow, other: Overflow) -> Overflow {
    if matches!(other, Overflow::Visible | Overflow::Clip) {
        value
    } else {
        match value {
            Overflow::Visible => Overflow::Auto,
            Overflow::Clip => Overflow::Hidden,
            Overflow::Hidden | Overflow::Auto | Overflow::Scroll => value,
        }
    }
}

fn user_agent_style(tag_name: &str, inherited: ComputedStyle, has_href: bool) -> ComputedStyle {
    let mut style = ComputedStyle {
        color: inherited.color,
        caret_color: inherited.caret_color,
        visibility: inherited.visibility,
        pointer_events: inherited.pointer_events,
        cursor: if has_href {
            Cursor::Pointer
        } else {
            inherited.cursor
        },
        text_align: inherited.text_align,
        text_align_last: inherited.text_align_last,
        text_indent: inherited.text_indent,
        text_indent_percentage_component: inherited.text_indent_percentage_component,
        text_indent_each_line: inherited.text_indent_each_line,
        text_indent_hanging: inherited.text_indent_hanging,
        word_spacing: inherited.word_spacing,
        letter_spacing: inherited.letter_spacing,
        white_space: inherited.white_space,
        text_transform: inherited.text_transform,
        tab_size: inherited.tab_size,
        overflow_wrap: inherited.overflow_wrap,
        word_break: inherited.word_break,
        line_break: inherited.line_break,
        font_size: inherited.font_size,
        line_height: inherited.line_height,
        font_weight: inherited.font_weight,
        italic: inherited.italic,
        ..ComputedStyle::default()
    };

    style.display =
        if tag_name.eq_ignore_ascii_case("details") || tag_name.eq_ignore_ascii_case("summary") {
            Display::Block
        } else {
            match tag_name {
                "head" | "link" | "meta" | "script" | "style" | "title" => Display::None,
                "html" | "body" | "address" | "article" | "aside" | "blockquote" | "div"
                | "footer" | "header" | "main" | "nav" | "ol" | "p" | "pre" | "section" | "ul"
                | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li" | "table" => Display::Block,
                _ => Display::Inline,
            }
        };

    match tag_name {
        "b" | "strong" => style.font_weight = 700,
        "i" | "em" => style.italic = true,
        "del" | "s" | "strike" => {
            style.text_decoration_line = TextDecorationLine::LineThrough;
        }
        "pre" => style.white_space = WhiteSpace::Pre,
        "p" => {
            style.margin_top = 8.0;
            style.margin_bottom = 8.0;
        }
        "h1" => {
            style.font_size = 32.0;
            style.margin_top = 12.0;
            style.margin_bottom = 8.0;
        }
        "h2" => {
            style.font_size = 24.0;
            style.margin_top = 10.0;
            style.margin_bottom = 6.0;
        }
        "small" => style.font_size = inherited.font_size * 0.8,
        "th" => {
            style.text_align = TextAlign::Center;
            style.font_weight = 700;
        }
        "a" if has_href => {
            style.color = Color::rgb(0, 0, 238);
            style.text_decoration_line = TextDecorationLine::Underline;
        }
        _ => {}
    }
    style
}

fn is_text_input_element(element: &acro_dom::ElementData) -> bool {
    if !element.tag_name.eq_ignore_ascii_case("input") {
        return false;
    }
    let Some(input_type) = element
        .attributes
        .iter()
        .find(|attribute| attribute.name.eq_ignore_ascii_case("type"))
        .map(|attribute| attribute.value.as_ref())
    else {
        return true;
    };
    [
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
    .all(|known_type| !input_type.eq_ignore_ascii_case(known_type))
}

fn is_button_input_element(element: &acro_dom::ElementData) -> bool {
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

fn is_placeholder_text_control(element: &acro_dom::ElementData) -> bool {
    (is_text_input_element(element) || element.tag_name.eq_ignore_ascii_case("textarea"))
        && element
            .attributes
            .iter()
            .any(|attribute| attribute.name.eq_ignore_ascii_case("placeholder"))
}

fn apply_text_input_user_agent_style(style: &mut ComputedStyle) {
    apply_input_control_user_agent_style(style);
    style.cursor = Cursor::Text;
}

fn apply_button_input_user_agent_style(style: &mut ComputedStyle) {
    apply_input_control_user_agent_style(style);
    style.cursor = Cursor::Pointer;
}

fn apply_input_control_user_agent_style(style: &mut ComputedStyle) {
    style.background = Color::rgb(255, 255, 255);
    style.border.widths = [1.0; 4];
    style.border.styles = [BorderStyle::Solid; 4];
    style
        .border
        .set_colors([Some(Color::rgb(118, 118, 118)); 4]);
    style.padding_top = 2.0;
    style.padding_right = 2.0;
    style.padding_bottom = 2.0;
    style.padding_left = 2.0;
}

#[cfg(test)]
mod tests {
    use acro_dom::{Attribute, Document, NodeKind};
    use acro_html::parse;

    use super::css;
    use super::{
        AbsoluteInsetEdges, AbsoluteInsetOverride, AlignContent, AlignItems, AlignSelf,
        BackgroundClip, BorderStyle, BoxSizing, CanvasBackground, CaretColor, Color, ComputedStyle,
        Display, FlexBasis, FlexDirection, FlexWrap, Hyphens, JustifyContent, LengthPercentage,
        LineBreak, LineHeight, LinkedStylesheetError, LinkedStylesheetSource,
        MAX_LINKED_STYLESHEET_SOURCE_BYTES, MAX_LINKED_STYLESHEET_SOURCES, MediaViewport,
        ObjectFit, ObjectPosition, OutlineStyle, Overflow, OverflowWrap, OverscrollBehavior,
        OverscrollBehaviorAxes, PointerEvents, Position, RadiusPair, ScrollbarColor,
        ScrollbarStyle, ScrollbarWidth, StyleInteractionState, TabSize, TextAlign, TextAlignLast,
        TextDecorationLine, TextDecorationStyle, TextJustify, TextTransform, TextTransformCase,
        TextTransformComponents, UserSelect, VerticalAlign, Visibility, WhiteSpace, WordBreak,
        author_styles, compute_styles, compute_styles_with_hover_target,
        compute_styles_with_interaction_state, compute_styles_with_linked_stylesheets,
        compute_styles_with_linked_stylesheets_for_viewport, should_build_author_rule_index,
    };
    use acro_foundation::{Cursor, NodeId};

    fn node_with_id(document: &Document, id_value: &str) -> NodeId {
        document
            .node_ids()
            .find(|id| {
                matches!(document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == id_value))
            })
            .unwrap()
    }

    fn stylesheet_link(document: &Document) -> NodeId {
        document
            .node_ids()
            .find(|id| {
                matches!(document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("link"))
            })
            .unwrap()
    }

    #[test]
    fn linked_stylesheet_rules_follow_tree_order_and_inline_styles_still_win() {
        let mut document = Document::new();
        let html = document.create_element("html", Vec::new()).unwrap();
        let head = document.create_element("head", Vec::new()).unwrap();
        let body = document.create_element("body", Vec::new()).unwrap();
        document.append_child(document.root(), html).unwrap();
        document.append_child(html, head).unwrap();
        document.append_child(html, body).unwrap();

        let style_allocated_last = document.create_element("style", Vec::new()).unwrap();
        let style_text = document.create_text("p { color: blue; }").unwrap();
        document
            .append_child(style_allocated_last, style_text)
            .unwrap();
        let link = document
            .create_element(
                "link",
                vec![
                    Attribute::new("rel", "stylesheet"),
                    Attribute::new("href", "linked.css"),
                ],
            )
            .unwrap();
        let style_allocated_first = document.create_element("style", Vec::new()).unwrap();
        let style_text = document.create_text("p { color: red; }").unwrap();
        document
            .append_child(style_allocated_first, style_text)
            .unwrap();
        let target = document
            .create_element("p", vec![Attribute::new("id", "target")])
            .unwrap();
        let inline = document
            .create_element(
                "p",
                vec![
                    Attribute::new("id", "inline"),
                    Attribute::new("style", "color: yellow"),
                ],
            )
            .unwrap();

        document.append_child(head, style_allocated_first).unwrap();
        document.append_child(head, link).unwrap();
        document.append_child(head, style_allocated_last).unwrap();
        document.append_child(body, target).unwrap();
        document.append_child(body, inline).unwrap();

        let linked_source = LinkedStylesheetSource {
            link_node: link,
            source: "p { color: green; }",
        };
        let styles = compute_styles_with_linked_stylesheets(&document, &[linked_source]).unwrap();

        assert_eq!(
            styles.get(node_with_id(&document, "target")).color,
            Color::rgb(0, 0, 255)
        );
        assert_eq!(
            styles.get(node_with_id(&document, "inline")).color,
            Color::rgb(255, 255, 0)
        );
    }

    #[test]
    fn linked_stylesheet_media_uses_viewport_and_preserves_matching_cascade_order() {
        let document = parse(
            "<head><link id='wide' rel='stylesheet' href='wide.css' media='print, screen and (min-width: 320px) and (max-height: 200px)'><link id='narrow' rel='stylesheet' href='narrow.css' media='screen and (max-width: 319px)'><link id='unsupported' rel='stylesheet' href='unsupported.css' media='screen and (orientation: sideways)'></head><body><p id='target'>viewport</p></body>",
        )
        .unwrap();
        let target = node_with_id(&document, "target");
        let sources = [
            LinkedStylesheetSource {
                link_node: node_with_id(&document, "wide"),
                source: "#target { color: red; }",
            },
            LinkedStylesheetSource {
                link_node: node_with_id(&document, "narrow"),
                source: "#target { color: blue; }",
            },
            LinkedStylesheetSource {
                link_node: node_with_id(&document, "unsupported"),
                source: "#target { color: green; }",
            },
        ];

        let wide = compute_styles_with_linked_stylesheets_for_viewport(
            &document,
            &sources,
            MediaViewport::new(320.0, 200.0),
        )
        .unwrap();
        assert_eq!(wide.get(target).color, Color::rgb(255, 0, 0));

        let narrow = compute_styles_with_linked_stylesheets_for_viewport(
            &document,
            &sources,
            MediaViewport::new(319.0, 200.0),
        )
        .unwrap();
        assert_eq!(narrow.get(target).color, Color::rgb(0, 0, 255));
    }

    #[test]
    fn media_groups_preserve_order_across_embedded_and_linked_stylesheets() {
        let document = parse(
            "<head><style>#target { color: black; } @media screen and (min-width: 320px) { #target { color: red; } }</style><link id='linked' rel='stylesheet' href='linked.css'></head><body><p id='target'>viewport</p></body>",
        )
        .unwrap();
        let target = node_with_id(&document, "target");
        let linked_source = LinkedStylesheetSource {
            link_node: node_with_id(&document, "linked"),
            source: "@media (orientation: landscape) { #target { color: green; } }",
        };

        let landscape = compute_styles_with_linked_stylesheets_for_viewport(
            &document,
            &[linked_source],
            MediaViewport::new(400.0, 300.0),
        )
        .unwrap();
        assert_eq!(landscape.get(target).color, Color::rgb(0, 128, 0));

        let portrait = compute_styles_with_linked_stylesheets_for_viewport(
            &document,
            &[linked_source],
            MediaViewport::new(400.0, 500.0),
        )
        .unwrap();
        assert_eq!(portrait.get(target).color, Color::rgb(255, 0, 0));

        let narrow = compute_styles_with_linked_stylesheets_for_viewport(
            &document,
            &[linked_source],
            MediaViewport::new(319.0, 400.0),
        )
        .unwrap();
        assert_eq!(narrow.get(target).color, Color::BLACK);
    }

    #[test]
    fn aspect_ratio_media_controls_linked_sheets_style_attributes_and_groups() {
        let document = parse(
            "<head><link id='ratio-link' rel='stylesheet' href='ratio.css' media='screen and (aspect-ratio: 16/9)'><style media='screen and (max-aspect-ratio: 4/3)'>#style-target { color: green; }</style><style>@media (min-aspect-ratio: 16/9) { #style-target { color: red; } }</style></head><body><p id='link-target'>linked</p><p id='style-target'>embedded</p></body>",
        )
        .unwrap();
        let linked_source = LinkedStylesheetSource {
            link_node: node_with_id(&document, "ratio-link"),
            source: "#link-target { color: blue; }",
        };
        let link_target = node_with_id(&document, "link-target");
        let style_target = node_with_id(&document, "style-target");

        let wide = compute_styles_with_linked_stylesheets_for_viewport(
            &document,
            &[linked_source],
            MediaViewport::new(1920.0, 1080.0),
        )
        .unwrap();
        assert_eq!(wide.get(link_target).color, Color::rgb(0, 0, 255));
        assert_eq!(wide.get(style_target).color, Color::rgb(255, 0, 0));

        let four_by_three = compute_styles_with_linked_stylesheets_for_viewport(
            &document,
            &[linked_source],
            MediaViewport::new(1600.0, 1200.0),
        )
        .unwrap();
        assert_eq!(four_by_three.get(link_target).color, Color::BLACK);
        assert_eq!(four_by_three.get(style_target).color, Color::rgb(0, 128, 0));

        let without_viewport = compute_styles(&document);
        assert_eq!(without_viewport.get(link_target).color, Color::BLACK);
        assert_eq!(without_viewport.get(style_target).color, Color::BLACK);
    }

    #[test]
    fn style_element_media_uses_viewport_and_keeps_active_sheet_order() {
        let document = parse(
            "<head><style>#target { color: black; }</style><style media='screen'>#target { color: red; }</style><style media='screen and (min-width: 300px)'>#target { color: blue; }</style><style media='screen and (min-width: 320px)'>#target { color: green; }</style><style media='screen and (max-width: 319px)'>#target { color: yellow; }</style><style media=''>#target { color: white; }</style></head><body><p id='target'>viewport</p></body>",
        )
        .unwrap();
        let target = node_with_id(&document, "target");

        assert_eq!(
            compute_styles(&document).get(target).color,
            Color::rgb(255, 0, 0)
        );

        let wide = compute_styles_with_linked_stylesheets_for_viewport(
            &document,
            &[],
            MediaViewport::new(320.0, 200.0),
        )
        .unwrap();
        assert_eq!(wide.get(target).color, Color::rgb(0, 128, 0));

        let narrow = compute_styles_with_linked_stylesheets_for_viewport(
            &document,
            &[],
            MediaViewport::new(319.0, 200.0),
        )
        .unwrap();
        assert_eq!(narrow.get(target).color, Color::rgb(255, 255, 0));
    }

    #[test]
    fn oversized_embedded_stylesheet_is_skipped_before_later_sources() {
        let oversized = format!(
            "<style>#target {{ color: red; }}{}</style>",
            " ".repeat(css::MAX_STYLESHEET_BYTES)
        );
        let html = format!(
            "{oversized}<style>#target {{ color: blue; }}</style><p id='target'>bounded</p>"
        );
        let document = parse(&html).unwrap();
        let styles = compute_styles(&document);

        assert_eq!(
            styles.get(node_with_id(&document, "target")).color,
            Color::rgb(0, 0, 255)
        );
    }

    #[test]
    fn linked_stylesheet_inputs_are_bounded_and_tied_to_active_head_links() {
        let document = parse(
            "<head><link rel='stylesheet' href='site.css'><link rel='stylesheet' href='disabled.css' disabled><link id='alternate-link' rel='ALTERNATE stylesheet' href='alternate.css' title='dark'><link id='unsupported-type-link' rel='stylesheet' href='plain.css' type='text/plain'><link id='malformed-type-link' rel='stylesheet' href='malformed.css' type='; charset=utf-8'><link id='empty-type-link' rel='stylesheet' href='empty.css' type=''><link id='whitespace-type-link' rel='stylesheet' href='whitespace.css' type='  '></head><body><link id='body-link' rel='stylesheet' href='body.css'></body>",
        )
        .unwrap();
        let link = stylesheet_link(&document);
        let disabled = document
            .node_ids()
            .find(|id| {
                matches!(document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "disabled"))
            })
            .unwrap();

        let duplicate = [
            LinkedStylesheetSource {
                link_node: link,
                source: "p { color: red; }",
            },
            LinkedStylesheetSource {
                link_node: link,
                source: "p { color: blue; }",
            },
        ];
        assert!(matches!(
            compute_styles_with_linked_stylesheets(&document, &duplicate),
            Err(LinkedStylesheetError::DuplicateLinkNode)
        ));
        assert!(matches!(
            compute_styles_with_linked_stylesheets(
                &document,
                &[LinkedStylesheetSource {
                    link_node: disabled,
                    source: "p { color: red; }",
                }]
            ),
            Err(LinkedStylesheetError::DisabledLinkNode)
        ));

        let alternate_link = node_with_id(&document, "alternate-link");
        assert!(matches!(
            compute_styles_with_linked_stylesheets(
                &document,
                &[LinkedStylesheetSource {
                    link_node: alternate_link,
                    source: "p { color: red; }",
                }]
            ),
            Err(LinkedStylesheetError::AlternateStylesheetNode)
        ));

        let unsupported_type_link = node_with_id(&document, "unsupported-type-link");
        assert!(matches!(
            compute_styles_with_linked_stylesheets(
                &document,
                &[LinkedStylesheetSource {
                    link_node: unsupported_type_link,
                    source: "p { color: red; }",
                }]
            ),
            Err(LinkedStylesheetError::UnsupportedType)
        ));

        let empty_type_link = node_with_id(&document, "empty-type-link");
        assert!(matches!(
            compute_styles_with_linked_stylesheets(
                &document,
                &[LinkedStylesheetSource {
                    link_node: empty_type_link,
                    source: "p { color: red; }",
                }]
            ),
            Err(LinkedStylesheetError::UnsupportedType)
        ));

        let whitespace_type_link = node_with_id(&document, "whitespace-type-link");
        assert!(matches!(
            compute_styles_with_linked_stylesheets(
                &document,
                &[LinkedStylesheetSource {
                    link_node: whitespace_type_link,
                    source: "p { color: red; }",
                }]
            ),
            Err(LinkedStylesheetError::UnsupportedType)
        ));

        let malformed_type_link = node_with_id(&document, "malformed-type-link");
        assert!(matches!(
            compute_styles_with_linked_stylesheets(
                &document,
                &[LinkedStylesheetSource {
                    link_node: malformed_type_link,
                    source: "p { color: red; }",
                }]
            ),
            Err(LinkedStylesheetError::UnsupportedType)
        ));

        let body_link = node_with_id(&document, "body-link");
        assert!(matches!(
            compute_styles_with_linked_stylesheets(
                &document,
                &[LinkedStylesheetSource {
                    link_node: body_link,
                    source: "p { color: red; }",
                }]
            ),
            Err(LinkedStylesheetError::InvalidLinkNode)
        ));

        let large_source = "x".repeat(MAX_LINKED_STYLESHEET_SOURCE_BYTES + 1);
        assert!(matches!(
            compute_styles_with_linked_stylesheets(
                &document,
                &[LinkedStylesheetSource {
                    link_node: link,
                    source: &large_source,
                }]
            ),
            Err(LinkedStylesheetError::SourceBytesExceeded)
        ));

        let many_links = (0..=MAX_LINKED_STYLESHEET_SOURCES)
            .map(|_| LinkedStylesheetSource {
                link_node: link,
                source: "",
            })
            .collect::<Vec<_>>();
        assert!(matches!(
            compute_styles_with_linked_stylesheets(&document, &many_links),
            Err(LinkedStylesheetError::TooManySources)
        ));

        let missing_href_document =
            parse("<html><head><link rel='stylesheet'></head><body></body></html>").unwrap();
        let missing_href_link = stylesheet_link(&missing_href_document);
        assert!(matches!(
            compute_styles_with_linked_stylesheets(
                &missing_href_document,
                &[LinkedStylesheetSource {
                    link_node: missing_href_link,
                    source: "p { color: red; }",
                }]
            ),
            Err(LinkedStylesheetError::InvalidLinkNode)
        ));
    }

    #[test]
    fn flex_display_and_alignment_properties_cascade() {
        let document = parse(
            "<style>.row { display:flex; justify-content:space-between; align-items:center; }</style><div class='row'><div id='item'>x</div></div><div id='aliases' style='display:flex;justify-content:start;align-items:end'></div><div id='start-alias' style='display:flex;justify-content:flex-start;align-items:start'></div><div id='end-alias' style='display:flex;justify-content:end'></div><div id='flex-end-alias' style='display:flex;justify-content:flex-end'></div><div id='around' style='display:flex;justify-content:space-around'></div><div id='evenly' style='display:flex;justify-content:space-evenly'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let row = document
            .node_ids()
            .find(|id| {
                matches!(document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "class" && &*attribute.value == "row"))
            })
            .unwrap();
        let item = document
            .node_ids()
            .find(|id| {
                matches!(document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "item"))
            })
            .unwrap();
        let aliases = document
            .node_ids()
            .find(|id| {
                matches!(document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "aliases"))
            })
            .unwrap();
        let around = document
            .node_ids()
            .find(|id| {
                matches!(document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "around"))
            })
            .unwrap();
        let start_alias = node_with_id(&document, "start-alias");
        let end_alias = node_with_id(&document, "end-alias");
        let flex_end_alias = node_with_id(&document, "flex-end-alias");
        let evenly = document
            .node_ids()
            .find(|id| {
                matches!(document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "evenly"))
            })
            .unwrap();

        assert_eq!(styles.get(row).display, Display::Flex);
        assert_eq!(
            styles.get(row).justify_content,
            JustifyContent::SpaceBetween
        );
        assert_eq!(styles.get(row).align_items, AlignItems::Center);
        assert_eq!(styles.get(item).justify_content, JustifyContent::Normal);
        assert_eq!(styles.get(item).align_items, AlignItems::Stretch);
        assert_eq!(styles.get(item).align_self, AlignSelf::Auto);
        assert_eq!(styles.get(aliases).justify_content, JustifyContent::Start);
        assert_eq!(styles.get(aliases).align_items, AlignItems::End);
        assert_eq!(
            styles.get(start_alias).justify_content,
            JustifyContent::FlexStart
        );
        assert_eq!(styles.get(start_alias).align_items, AlignItems::Start);
        assert_eq!(styles.get(end_alias).justify_content, JustifyContent::End);
        assert_eq!(
            styles.get(flex_end_alias).justify_content,
            JustifyContent::FlexEnd
        );
        assert_eq!(
            styles.get(around).justify_content,
            JustifyContent::SpaceAround
        );
        assert_eq!(
            styles.get(evenly).justify_content,
            JustifyContent::SpaceEvenly
        );
    }

    #[test]
    fn justify_content_css_wide_values_follow_non_inherited_cascade_defaults() {
        let document = parse(
            "<style>#sheet-important { justify-content: inherit !important; } #important-value { justify-content: flex-start !important; }</style><div id='root' style='justify-content:inherit'><div id='parent' style='justify-content:space-evenly'><div id='inherit' style='justify-content:inherit'></div><div id='normal' style='justify-content:normal'></div><div id='initial' style='justify-content:space-between;justify-content:initial'></div><div id='unset' style='justify-content:space-between;justify-content:unset'></div><div id='omitted'></div><div id='source-inherit' style='justify-content:flex-end;justify-content:inherit'></div><div id='source-value' style='justify-content:inherit;justify-content:flex-end'></div><div id='sheet-important' style='justify-content:flex-start'></div><div id='inline-important' style='justify-content:inherit!important;justify-content:flex-start'></div><div id='important-value' style='justify-content:inherit'></div><div id='invalid' style='justify-content:flex-end;justify-content:inherit start'></div></div><div id='safe-parent' style='justify-content:safe end'><div id='safe-inherit' style='justify-content:inherit'></div></div><div id='unsafe-parent' style='justify-content:unsafe center'><div id='unsafe-inherit' style='justify-content:inherit'></div></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let justify_content = |id| styles.get(node_with_id(&document, id)).justify_content;

        assert_eq!(justify_content("root"), JustifyContent::Normal);
        assert_eq!(justify_content("parent"), JustifyContent::SpaceEvenly);
        assert_eq!(justify_content("inherit"), JustifyContent::SpaceEvenly);
        assert_eq!(justify_content("normal"), JustifyContent::Normal);
        assert_eq!(justify_content("initial"), JustifyContent::Normal);
        assert_eq!(justify_content("unset"), JustifyContent::Normal);
        assert_eq!(justify_content("omitted"), JustifyContent::Normal);
        assert_eq!(
            justify_content("source-inherit"),
            JustifyContent::SpaceEvenly
        );
        assert_eq!(justify_content("source-value"), JustifyContent::FlexEnd);
        assert_eq!(
            justify_content("sheet-important"),
            JustifyContent::SpaceEvenly
        );
        assert_eq!(
            justify_content("inline-important"),
            JustifyContent::SpaceEvenly
        );
        assert_eq!(
            justify_content("important-value"),
            JustifyContent::FlexStart
        );
        assert_eq!(justify_content("invalid"), JustifyContent::FlexEnd);
        assert_eq!(justify_content("safe-parent"), JustifyContent::SafeEnd);
        assert_eq!(justify_content("safe-inherit"), JustifyContent::SafeEnd);
        assert_eq!(
            justify_content("unsafe-parent"),
            JustifyContent::UnsafeCenter
        );
        assert_eq!(
            justify_content("unsafe-inherit"),
            JustifyContent::UnsafeCenter
        );
    }

    #[test]
    fn flex_direction_is_non_inherited_and_keeps_column_values_for_fallback() {
        let document = parse(
            "<div id='parent' style='display:flex;flex-direction:row-reverse'><div id='child' style='display:flex'></div></div><div id='row' style='flex-direction:row'></div><div id='column' style='display:flex;flex-direction:column'></div><div id='column-reverse' style='display:flex;flex-direction:column-reverse'></div><div id='invalid' style='display:flex;flex-direction:row-reverses'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        assert_eq!(
            styles.get(node_with_id(&document, "parent")).flex_direction,
            FlexDirection::RowReverse
        );
        assert_eq!(
            styles.get(node_with_id(&document, "child")).flex_direction,
            FlexDirection::Row
        );
        assert_eq!(
            styles.get(node_with_id(&document, "row")).flex_direction,
            FlexDirection::Row
        );
        assert_eq!(
            styles.get(node_with_id(&document, "column")).flex_direction,
            FlexDirection::Column
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "column-reverse"))
                .flex_direction,
            FlexDirection::ColumnReverse
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "invalid"))
                .flex_direction,
            FlexDirection::Row
        );
    }

    #[test]
    fn flex_direction_css_wide_values_follow_initial_unset_inherit_and_cascade() {
        let document = parse(
            "<html id='root' style='flex-direction:inherit'><style>#sheet-important { flex-direction: inherit !important; }</style><body><div id='parent' style='flex-direction:row-reverse'><div id='inherit' style='flex-direction:inherit'></div><div id='unset' style='flex-direction:unset'></div><div id='initial' style='flex-direction:initial'></div><div id='initial-after' style='flex-direction:row-reverse;flex-direction:initial'></div><div id='inherit-after' style='flex-direction:row;flex-direction:inherit'></div><div id='sheet-important' style='flex-direction:row'></div><div id='inline-important' style='flex-direction:inherit!important;flex-direction:row'></div><div id='invalid' style='flex-direction:column-reverse;flex-direction:inherit row'></div><div id='shorthand' style='flex-direction:column-reverse;flex-flow:inherit'></div><div id='child'></div></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let direction_for =
            |target: &str| styles.get(node_with_id(&document, target)).flex_direction;

        assert_eq!(direction_for("root"), FlexDirection::Row);
        assert_eq!(direction_for("parent"), FlexDirection::RowReverse);
        assert_eq!(direction_for("inherit"), FlexDirection::RowReverse);
        assert_eq!(direction_for("unset"), FlexDirection::Row);
        assert_eq!(direction_for("initial"), FlexDirection::Row);
        assert_eq!(direction_for("initial-after"), FlexDirection::Row);
        assert_eq!(direction_for("inherit-after"), FlexDirection::RowReverse);
        assert_eq!(direction_for("sheet-important"), FlexDirection::RowReverse);
        assert_eq!(direction_for("inline-important"), FlexDirection::RowReverse);
        assert_eq!(direction_for("invalid"), FlexDirection::ColumnReverse);
        assert_eq!(direction_for("shorthand"), FlexDirection::RowReverse);
        assert_eq!(direction_for("child"), FlexDirection::Row);
    }

    #[test]
    fn flex_wrap_is_non_inherited_and_ignores_unsupported_values() {
        let document = parse(
            "<style>.row{flex-wrap:wrap}</style><div id='row' class='row'><div id='child'></div></div><div id='reverse' style='flex-wrap:wrap-reverse'><div id='reverse-child'></div></div><div id='nowrap' style='flex-wrap:nowrap'></div><div id='unsupported' style='flex-wrap:wrap-reverses'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        assert_eq!(
            styles.get(node_with_id(&document, "row")).flex_wrap,
            FlexWrap::Wrap
        );
        assert_eq!(
            styles.get(node_with_id(&document, "child")).flex_wrap,
            FlexWrap::NoWrap
        );
        assert_eq!(
            styles.get(node_with_id(&document, "reverse")).flex_wrap,
            FlexWrap::WrapReverse
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "reverse-child"))
                .flex_wrap,
            FlexWrap::NoWrap
        );
        assert_eq!(
            styles.get(node_with_id(&document, "nowrap")).flex_wrap,
            FlexWrap::NoWrap
        );
        assert_eq!(
            styles.get(node_with_id(&document, "unsupported")).flex_wrap,
            FlexWrap::NoWrap
        );
    }

    #[test]
    fn flex_wrap_css_wide_values_follow_initial_unset_inherit_and_cascade() {
        let document = parse(
            "<html id='root' style='flex-wrap:inherit'><style>#sheet-important { flex-wrap: inherit !important; }</style><body><div id='parent' style='flex-wrap:wrap-reverse'><div id='inherit' style='flex-wrap:inherit'></div><div id='unset' style='flex-wrap:unset'></div><div id='initial' style='flex-wrap:initial'></div><div id='initial-after' style='flex-wrap:wrap-reverse;flex-wrap:initial'></div><div id='inherit-after' style='flex-wrap:nowrap;flex-wrap:inherit'></div><div id='sheet-important' style='flex-wrap:nowrap'></div><div id='inline-important' style='flex-wrap:inherit!important;flex-wrap:wrap'></div><div id='invalid' style='flex-wrap:wrap;flex-wrap:inherit wrap'></div><div id='shorthand' style='flex-wrap:wrap;flex-flow:inherit'></div><div id='child'></div></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let wrap_for = |target: &str| styles.get(node_with_id(&document, target)).flex_wrap;

        assert_eq!(wrap_for("root"), FlexWrap::NoWrap);
        assert_eq!(wrap_for("parent"), FlexWrap::WrapReverse);
        assert_eq!(wrap_for("inherit"), FlexWrap::WrapReverse);
        assert_eq!(wrap_for("unset"), FlexWrap::NoWrap);
        assert_eq!(wrap_for("initial"), FlexWrap::NoWrap);
        assert_eq!(wrap_for("initial-after"), FlexWrap::NoWrap);
        assert_eq!(wrap_for("inherit-after"), FlexWrap::WrapReverse);
        assert_eq!(wrap_for("sheet-important"), FlexWrap::WrapReverse);
        assert_eq!(wrap_for("inline-important"), FlexWrap::WrapReverse);
        assert_eq!(wrap_for("invalid"), FlexWrap::Wrap);
        assert_eq!(wrap_for("shorthand"), FlexWrap::WrapReverse);
        assert_eq!(wrap_for("child"), FlexWrap::NoWrap);
    }

    #[test]
    fn order_css_wide_values_follow_initial_unset_inherit_and_cascade() {
        let document = parse(
            "<html id='root' style='order:inherit'><body><style>.item{order:8} #sheet-important{order:9!important} #inline-important{order:9!important}</style><div id='parent' style='order:7'><div id='inherit' style='order:InHeRiT'></div><div id='unset' style='order:unset'></div><div id='initial' style='order:INITIAL'></div><div id='initial-after' style='order:8;order:initial'></div><div id='inherit-after' style='order:0;order:inherit'></div><div id='child'></div></div><div id='source' style='order:2;order:-3'></div><div id='important' style='order:4!important;order:-1'></div><div id='stylesheet' class='item'></div><div id='sheet-important' style='order:2'></div><div id='inline-important' style='order:4!important;order:3'></div><div id='invalid' style='order:5;order:2147483648'></div><div id='malformed' style='order:6;order:inherit 1'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |id| styles.get(node_with_id(&document, id));

        assert_eq!(style_for("root").order, 0);
        assert_eq!(style_for("parent").order, 7);
        assert_eq!(style_for("inherit").order, 7);
        assert_eq!(style_for("unset").order, 0);
        assert_eq!(style_for("initial").order, 0);
        assert_eq!(style_for("initial-after").order, 0);
        assert_eq!(style_for("inherit-after").order, 7);
        assert_eq!(style_for("child").order, 0);
        assert_eq!(style_for("source").order, -3);
        assert_eq!(style_for("important").order, 4);
        assert_eq!(style_for("stylesheet").order, 8);
        assert_eq!(style_for("sheet-important").order, 9);
        assert_eq!(style_for("inline-important").order, 4);
        assert_eq!(style_for("invalid").order, 5);
        assert_eq!(style_for("malformed").order, 6);
    }

    #[test]
    fn flex_flow_shorthand_cascades_atomically_and_resets_omitted_components() {
        let document = parse(
            "<div id='direction-after' style='flex-flow:row-reverse wrap;flex-direction:row'></div><div id='wrap-after' style='flex-flow:row-reverse wrap;flex-wrap:nowrap'></div><div id='shorthand-after' style='flex-direction:column-reverse;flex-wrap:wrap-reverse;flex-flow:wrap'></div><div id='important' style='flex-flow:row-reverse wrap-reverse!important;flex-direction:row;flex-wrap:nowrap'></div><div id='invalid' style='flex-flow:column-reverse wrap-reverse;flex-flow:row row-reverse'></div><div id='parent' style='flex-flow:row-reverse wrap'><div id='child'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |id| styles.get(node_with_id(&document, id));

        assert_eq!(
            style_for("direction-after").flex_direction,
            FlexDirection::Row
        );
        assert_eq!(style_for("direction-after").flex_wrap, FlexWrap::Wrap);
        assert_eq!(
            style_for("wrap-after").flex_direction,
            FlexDirection::RowReverse
        );
        assert_eq!(style_for("wrap-after").flex_wrap, FlexWrap::NoWrap);
        assert_eq!(
            style_for("shorthand-after").flex_direction,
            FlexDirection::Row
        );
        assert_eq!(style_for("shorthand-after").flex_wrap, FlexWrap::Wrap);
        assert_eq!(
            style_for("important").flex_direction,
            FlexDirection::RowReverse
        );
        assert_eq!(style_for("important").flex_wrap, FlexWrap::WrapReverse);
        assert_eq!(
            style_for("invalid").flex_direction,
            FlexDirection::ColumnReverse
        );
        assert_eq!(style_for("invalid").flex_wrap, FlexWrap::WrapReverse);
        assert_eq!(
            style_for("parent").flex_direction,
            FlexDirection::RowReverse
        );
        assert_eq!(style_for("parent").flex_wrap, FlexWrap::Wrap);
        assert_eq!(style_for("child").flex_direction, FlexDirection::Row);
        assert_eq!(style_for("child").flex_wrap, FlexWrap::NoWrap);
    }

    #[test]
    fn flex_flow_css_wide_values_follow_initial_unset_inherit_and_cascade() {
        let document = parse(
            "<html id='root' style='flex-flow:inherit'><head><style>.item{flex-flow:row-reverse wrap}.important{flex-flow:row-reverse wrap!important}</style></head><body><div id='parent' style='flex-flow:column-reverse wrap-reverse'><div id='inherited' style='flex-flow:InHeRiT'></div><div id='initial' style='flex-direction:row-reverse;flex-wrap:wrap-reverse;flex-flow:INITIAL'></div><div id='unset' style='flex-direction:column;flex-wrap:wrap;flex-flow:unset'></div><div id='source' style='flex-flow:row;flex-flow:row-reverse wrap'></div><div id='inherit-after' style='flex-flow:row;flex-flow:inherit'></div><div id='direction-after' style='flex-flow:row-reverse wrap;flex-direction:row'></div><div id='wrap-after' style='flex-flow:row-reverse wrap;flex-wrap:nowrap'></div><div id='inline-important' style='flex-flow:row-reverse wrap!important;flex-direction:row;flex-wrap:nowrap'></div><div id='stylesheet' class='item'></div><div id='sheet-important' class='important' style='flex-flow:row;flex-direction:row;flex-wrap:nowrap'></div><div id='omitted'></div></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |id| styles.get(node_with_id(&document, id));
        let expect = |id, direction, wrap| {
            assert_eq!(style_for(id).flex_direction, direction, "{id}");
            assert_eq!(style_for(id).flex_wrap, wrap, "{id}");
        };

        expect("root", FlexDirection::Row, FlexWrap::NoWrap);
        expect(
            "parent",
            FlexDirection::ColumnReverse,
            FlexWrap::WrapReverse,
        );
        expect(
            "inherited",
            FlexDirection::ColumnReverse,
            FlexWrap::WrapReverse,
        );
        expect("initial", FlexDirection::Row, FlexWrap::NoWrap);
        expect("unset", FlexDirection::Row, FlexWrap::NoWrap);
        expect("source", FlexDirection::RowReverse, FlexWrap::Wrap);
        expect(
            "inherit-after",
            FlexDirection::ColumnReverse,
            FlexWrap::WrapReverse,
        );
        expect("direction-after", FlexDirection::Row, FlexWrap::Wrap);
        expect("wrap-after", FlexDirection::RowReverse, FlexWrap::NoWrap);
        expect(
            "inline-important",
            FlexDirection::RowReverse,
            FlexWrap::Wrap,
        );
        expect("stylesheet", FlexDirection::RowReverse, FlexWrap::Wrap);
        expect("sheet-important", FlexDirection::RowReverse, FlexWrap::Wrap);
        expect("omitted", FlexDirection::Row, FlexWrap::NoWrap);
    }

    #[test]
    fn flex_basis_grow_and_shrink_cascade_without_inheritance() {
        let document = parse(
            "<style>.item{flex-basis:30px;flex-grow:2;flex-shrink:.75}</style><div id='parent' style='flex-basis:9px;flex-grow:9;flex-shrink:9'><div id='stylesheet' class='item'></div><div id='inline' class='item' style='flex-basis:10px;flex-basis:-1px;flex-grow:.5;flex-grow:-1;flex-shrink:.5;flex-shrink:-1'></div><div id='default'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        assert_eq!(
            styles.get(node_with_id(&document, "parent")).flex_basis,
            FlexBasis::Length(9.0)
        );
        assert_eq!(styles.get(node_with_id(&document, "parent")).flex_grow, 9.0);
        assert_eq!(
            styles.get(node_with_id(&document, "parent")).flex_shrink,
            9.0
        );
        assert_eq!(
            styles.get(node_with_id(&document, "stylesheet")).flex_grow,
            2.0
        );
        assert_eq!(
            styles.get(node_with_id(&document, "stylesheet")).flex_basis,
            FlexBasis::Length(30.0)
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "stylesheet"))
                .flex_shrink,
            0.75
        );
        assert_eq!(styles.get(node_with_id(&document, "inline")).flex_grow, 0.5);
        assert_eq!(
            styles.get(node_with_id(&document, "inline")).flex_basis,
            FlexBasis::Length(10.0)
        );
        assert_eq!(
            styles.get(node_with_id(&document, "inline")).flex_shrink,
            0.5
        );
        assert_eq!(
            styles.get(node_with_id(&document, "default")).flex_grow,
            0.0
        );
        assert_eq!(
            styles.get(node_with_id(&document, "default")).flex_basis,
            FlexBasis::Auto
        );
        assert_eq!(
            styles.get(node_with_id(&document, "default")).flex_shrink,
            1.0
        );
    }

    #[test]
    fn flex_grow_and_shrink_css_wide_values_cascade_without_default_inheritance() {
        let document = parse(
            "<div id='root' style='flex-grow:inherit;flex-shrink:InHeRiT'><div id='parent' style='flex-grow:2;flex-shrink:.25'><div id='inherit' style='flex-grow:inherit;flex-shrink:inherit'></div><div id='initial' style='flex-grow:initial;flex-shrink:INITIAL'></div><div id='unset' style='flex-grow:unset;flex-shrink:UnSeT'></div><div id='default'></div><div id='source-before' style='flex-grow:inherit;flex-grow:.5;flex-shrink:inherit;flex-shrink:.75'></div><div id='source-after' style='flex-grow:.5;flex-grow:inherit;flex-shrink:.75;flex-shrink:inherit'></div><div id='important-value' style='flex-grow:.5!important;flex-grow:inherit;flex-shrink:.75!important;flex-shrink:inherit'></div><div id='important-inherit' style='flex-grow:inherit!important;flex-grow:.5;flex-shrink:inherit!important;flex-shrink:.75'></div><div id='shorthand-before' style='flex-grow:inherit;flex-shrink:inherit;flex:1 2 12px'></div><div id='shorthand-after' style='flex:1 2 12px;flex-grow:inherit;flex-shrink:inherit'></div></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style = |id| styles.get(node_with_id(&document, id));

        assert_eq!(style("root").flex_grow, 0.0);
        assert_eq!(style("root").flex_shrink, 1.0);
        assert_eq!(style("parent").flex_grow, 2.0);
        assert_eq!(style("parent").flex_shrink, 0.25);
        assert_eq!(style("inherit").flex_grow, 2.0);
        assert_eq!(style("inherit").flex_shrink, 0.25);
        assert_eq!(style("initial").flex_grow, 0.0);
        assert_eq!(style("initial").flex_shrink, 1.0);
        assert_eq!(style("unset").flex_grow, 0.0);
        assert_eq!(style("unset").flex_shrink, 1.0);
        assert_eq!(style("default").flex_grow, 0.0);
        assert_eq!(style("default").flex_shrink, 1.0);
        assert_eq!(style("source-before").flex_grow, 0.5);
        assert_eq!(style("source-before").flex_shrink, 0.75);
        assert_eq!(style("source-after").flex_grow, 2.0);
        assert_eq!(style("source-after").flex_shrink, 0.25);
        assert_eq!(style("important-value").flex_grow, 0.5);
        assert_eq!(style("important-value").flex_shrink, 0.75);
        assert_eq!(style("important-inherit").flex_grow, 2.0);
        assert_eq!(style("important-inherit").flex_shrink, 0.25);
        assert_eq!(style("shorthand-before").flex_grow, 1.0);
        assert_eq!(style("shorthand-before").flex_shrink, 2.0);
        assert_eq!(style("shorthand-after").flex_grow, 2.0);
        assert_eq!(style("shorthand-after").flex_shrink, 0.25);
    }

    #[test]
    fn percentage_flex_basis_cascades_without_inheritance() {
        let document = parse(
            "<style>.sheet{flex-basis:25%}.cascade{flex-basis:30%;flex:1 2 40%;flex-basis:50%}.important{flex:1 2 35%!important;flex-basis:40%}</style><div id='parent' style='flex-basis:90%'><div id='sheet' class='sheet'></div><div id='cascade' class='cascade'></div><div id='important' class='important'></div><div id='inline' style='flex-basis:60%;flex:0 0 20%'></div><div id='default'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style = |id| styles.get(node_with_id(&document, id));

        assert_eq!(style("parent").flex_basis, FlexBasis::Percentage(90.0));
        assert_eq!(style("sheet").flex_basis, FlexBasis::Percentage(25.0));
        assert_eq!(style("cascade").flex_grow, 1.0);
        assert_eq!(style("cascade").flex_shrink, 2.0);
        assert_eq!(style("cascade").flex_basis, FlexBasis::Percentage(50.0));
        assert_eq!(style("important").flex_basis, FlexBasis::Percentage(35.0));
        assert_eq!(style("inline").flex_basis, FlexBasis::Percentage(20.0));
        assert_eq!(style("default").flex_basis, FlexBasis::Auto);
    }

    #[test]
    fn flex_basis_css_wide_values_cascade_without_default_inheritance() {
        let document = parse(
            "<div id='root' style='flex-basis:inherit'><div id='parent' style='flex-basis:20px;flex-basis:25%'><div id='inherit' style='flex-basis:inherit'></div><div id='source-before' style='flex-basis:inherit;flex-basis:12px'></div><div id='source-after' style='flex-basis:12px;flex-basis:inherit'></div><div id='initial' style='flex-basis:initial'></div><div id='unset' style='flex-basis:unset'></div><div id='default'></div><div id='important-value' style='flex-basis:12px!important;flex-basis:inherit'></div><div id='important-inherit' style='flex-basis:inherit!important;flex-basis:12px'></div><div id='shorthand-before' style='flex-basis:inherit;flex:1 0 12px'></div><div id='shorthand-after' style='flex:1 0 12px;flex-basis:inherit'></div></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style = |id| styles.get(node_with_id(&document, id));

        assert_eq!(style("root").flex_basis, FlexBasis::Auto);
        assert_eq!(style("parent").flex_basis, FlexBasis::Percentage(25.0));
        assert_eq!(style("inherit").flex_basis, FlexBasis::Percentage(25.0));
        assert_eq!(style("source-before").flex_basis, FlexBasis::Length(12.0));
        assert_eq!(
            style("source-after").flex_basis,
            FlexBasis::Percentage(25.0)
        );
        assert_eq!(style("initial").flex_basis, FlexBasis::Auto);
        assert_eq!(style("unset").flex_basis, FlexBasis::Auto);
        assert_eq!(style("default").flex_basis, FlexBasis::Auto);
        assert_eq!(style("important-value").flex_basis, FlexBasis::Length(12.0));
        assert_eq!(
            style("important-inherit").flex_basis,
            FlexBasis::Percentage(25.0)
        );
        assert_eq!(
            style("shorthand-before").flex_basis,
            FlexBasis::Length(12.0)
        );
        assert_eq!(
            style("shorthand-after").flex_basis,
            FlexBasis::Percentage(25.0)
        );
    }

    #[test]
    fn flex_shorthand_resets_longhands_and_preserves_cascade_order() {
        let document = parse(
            "<style>.before{flex-grow:7;flex:2 3 40px}.after{flex:2 3 40px;flex-grow:7}.reset{flex:5 4 30px;flex:none}.important{flex:1 2 25px!important;flex-grow:0}</style><div id='parent' style='flex:9 8 7px'><div id='before' class='before'></div><div id='after' class='after'></div><div id='reset' class='reset'></div><div id='important' class='important'></div><div id='default'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style = |id| styles.get(node_with_id(&document, id));

        assert_eq!(style("before").flex_grow, 2.0);
        assert_eq!(style("before").flex_shrink, 3.0);
        assert_eq!(style("before").flex_basis, FlexBasis::Length(40.0));
        assert_eq!(style("after").flex_grow, 7.0);
        assert_eq!(style("after").flex_shrink, 3.0);
        assert_eq!(style("after").flex_basis, FlexBasis::Length(40.0));
        assert_eq!(style("reset").flex_grow, 0.0);
        assert_eq!(style("reset").flex_shrink, 0.0);
        assert_eq!(style("reset").flex_basis, FlexBasis::Auto);
        assert_eq!(style("important").flex_grow, 1.0);
        assert_eq!(style("important").flex_shrink, 2.0);
        assert_eq!(style("important").flex_basis, FlexBasis::Length(25.0));
        assert_eq!(style("default").flex_grow, 0.0);
        assert_eq!(style("default").flex_shrink, 1.0);
        assert_eq!(style("default").flex_basis, FlexBasis::Auto);
    }

    #[test]
    fn flex_shorthand_css_wide_values_cascade_atomically() {
        let document = parse(
            "<div id='root' style='flex:inherit'><div id='parent' style='flex:2 3 12px'><div id='inherit' style='flex:InHeRiT'></div><div id='initial' style='flex:initial'></div><div id='unset' style='flex:UnSeT'></div><div id='default'></div><div id='source-before' style='flex:inherit;flex:1 2 9px'></div><div id='source-after' style='flex:1 2 9px;flex:inherit'></div><div id='important-value' style='flex:1 2 9px!important;flex:inherit'></div><div id='important-inherit' style='flex:inherit!important;flex:1 2 9px'></div><div id='longhand-before' style='flex-grow:7;flex:1 2 9px'></div><div id='longhand-after' style='flex:1 2 9px;flex-grow:7'></div></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style = |id| styles.get(node_with_id(&document, id));
        let tuple = |id| {
            let style = style(id);
            (style.flex_grow, style.flex_shrink, style.flex_basis)
        };

        assert_eq!(tuple("root"), (0.0, 1.0, FlexBasis::Auto));
        assert_eq!(tuple("parent"), (2.0, 3.0, FlexBasis::Length(12.0)));
        assert_eq!(tuple("inherit"), (2.0, 3.0, FlexBasis::Length(12.0)));
        assert_eq!(tuple("initial"), (0.0, 1.0, FlexBasis::Auto));
        assert_eq!(tuple("unset"), (0.0, 1.0, FlexBasis::Auto));
        assert_eq!(tuple("default"), (0.0, 1.0, FlexBasis::Auto));
        assert_eq!(tuple("source-before"), (1.0, 2.0, FlexBasis::Length(9.0)));
        assert_eq!(tuple("source-after"), (2.0, 3.0, FlexBasis::Length(12.0)));
        assert_eq!(tuple("important-value"), (1.0, 2.0, FlexBasis::Length(9.0)));
        assert_eq!(
            tuple("important-inherit"),
            (2.0, 3.0, FlexBasis::Length(12.0))
        );
        assert_eq!(tuple("longhand-before"), (1.0, 2.0, FlexBasis::Length(9.0)));
        assert_eq!(tuple("longhand-after"), (7.0, 2.0, FlexBasis::Length(9.0)));
    }

    #[test]
    fn flex_align_self_values_cascade_without_inheritance() {
        let document = parse(
            "<div style='display:flex;align-items:center'><div id='default'></div><div id='auto' style='align-self:auto'></div><div id='start' style='align-self:start'></div><div id='flex-start' style='align-self:flex-start'></div><div id='center' style='align-self:center'></div><div id='end' style='align-self:end'></div><div id='flex-end' style='align-self:flex-end'></div><div id='stretch' style='align-self:stretch'></div><div id='invalid' style='align-self:baseline'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        assert_eq!(
            styles.get(node_with_id(&document, "default")).align_self,
            AlignSelf::Auto
        );
        assert_eq!(
            styles.get(node_with_id(&document, "auto")).align_self,
            AlignSelf::Auto
        );
        assert_eq!(
            styles.get(node_with_id(&document, "start")).align_self,
            AlignSelf::Start
        );
        assert_eq!(
            styles.get(node_with_id(&document, "flex-start")).align_self,
            AlignSelf::FlexStart
        );
        assert_eq!(
            styles.get(node_with_id(&document, "center")).align_self,
            AlignSelf::Center
        );
        assert_eq!(
            styles.get(node_with_id(&document, "end")).align_self,
            AlignSelf::End
        );
        assert_eq!(
            styles.get(node_with_id(&document, "flex-end")).align_self,
            AlignSelf::FlexEnd
        );
        assert_eq!(
            styles.get(node_with_id(&document, "stretch")).align_self,
            AlignSelf::Stretch
        );
        assert_eq!(
            styles.get(node_with_id(&document, "invalid")).align_self,
            AlignSelf::Auto
        );
    }

    #[test]
    fn flex_align_self_css_wide_values_follow_cascade_and_remain_non_inherited() {
        let document = parse(
            "<style>#important-inherit { align-self:inherit !important } #important-value { align-self:flex-end !important }</style><html id='root' style='align-self:inherit'></html><div id='parent' style='align-self:center'><div id='inherit' style='align-self:inherit'></div><div id='initial' style='align-self:initial'></div><div id='unset' style='align-self:unset'></div><div id='omitted'></div><div id='source-inherit' style='align-self:flex-end;align-self:inherit'></div><div id='source-value' style='align-self:inherit;align-self:flex-end'></div><div id='important-inherit' style='align-self:flex-end'></div><div id='important-value' style='align-self:inherit'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let align_self = |id| styles.get(node_with_id(&document, id)).align_self;

        assert_eq!(align_self("root"), AlignSelf::Auto);
        assert_eq!(align_self("inherit"), AlignSelf::Center);
        assert_eq!(align_self("initial"), AlignSelf::Auto);
        assert_eq!(align_self("unset"), AlignSelf::Auto);
        assert_eq!(align_self("omitted"), AlignSelf::Auto);
        assert_eq!(align_self("source-inherit"), AlignSelf::Center);
        assert_eq!(align_self("source-value"), AlignSelf::FlexEnd);
        assert_eq!(align_self("important-inherit"), AlignSelf::Center);
        assert_eq!(align_self("important-value"), AlignSelf::FlexEnd);
    }

    #[test]
    fn flex_align_items_css_wide_values_follow_cascade_and_remain_non_inherited() {
        let document = parse(
            "<style>#important-inherit { align-items:inherit !important } #important-value { align-items:flex-end !important } #inline-important { align-items:flex-end !important }</style><html id='root' style='align-items:inherit'></html><div id='parent' style='align-items:center'><div id='inherit' style='align-items:inherit'></div><div id='initial' style='align-items:initial'></div><div id='unset' style='align-items:unset'></div><div id='omitted'></div><div id='source-inherit' style='align-items:flex-end;align-items:inherit'></div><div id='source-value' style='align-items:inherit;align-items:flex-end'></div><div id='important-inherit' style='align-items:flex-end'></div><div id='important-value' style='align-items:inherit'></div><div id='inline-important' style='align-items:inherit !important'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let align_items = |id| styles.get(node_with_id(&document, id)).align_items;

        assert_eq!(align_items("root"), AlignItems::Stretch);
        assert_eq!(align_items("inherit"), AlignItems::Center);
        assert_eq!(align_items("initial"), AlignItems::Stretch);
        assert_eq!(align_items("unset"), AlignItems::Stretch);
        assert_eq!(align_items("omitted"), AlignItems::Stretch);
        assert_eq!(align_items("source-inherit"), AlignItems::Center);
        assert_eq!(align_items("source-value"), AlignItems::FlexEnd);
        assert_eq!(align_items("important-inherit"), AlignItems::Center);
        assert_eq!(align_items("important-value"), AlignItems::FlexEnd);
        assert_eq!(align_items("inline-important"), AlignItems::Center);
    }

    #[test]
    fn flex_align_content_values_cascade_without_inheritance() {
        let document = parse(
            "<style>#important { align-content:flex-end !important }</style><div id='default'></div><div id='start' style='align-content:flex-start'></div><div id='center' style='align-content:center'></div><div id='end' style='align-content:flex-end'></div><div id='between' style='align-content:space-between'></div><div id='around' style='align-content:space-around'></div><div id='stretch' style='align-content:flex-start;align-content:stretch'></div><div id='invalid' style='align-content:baseline'></div><div id='parent' style='align-content:center'><div id='child'></div></div><div id='important' style='align-content:center'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let align_content = |id| styles.get(node_with_id(&document, id)).align_content;

        assert_eq!(align_content("default"), AlignContent::Stretch);
        assert_eq!(align_content("start"), AlignContent::FlexStart);
        assert_eq!(align_content("center"), AlignContent::Center);
        assert_eq!(align_content("end"), AlignContent::FlexEnd);
        assert_eq!(align_content("between"), AlignContent::SpaceBetween);
        assert_eq!(align_content("around"), AlignContent::SpaceAround);
        assert_eq!(align_content("stretch"), AlignContent::Stretch);
        assert_eq!(align_content("invalid"), AlignContent::Stretch);
        assert_eq!(align_content("parent"), AlignContent::Center);
        assert_eq!(align_content("child"), AlignContent::Stretch);
        assert_eq!(align_content("important"), AlignContent::FlexEnd);
    }

    #[test]
    fn flex_align_content_css_wide_values_follow_cascade_and_remain_non_inherited() {
        let document = parse(
            "<style>#important-inherit { align-content:inherit !important } #important-value { align-content:flex-end !important }</style><html id='root' style='align-content:inherit'></html><div id='parent' style='align-content:center'><div id='inherit' style='align-content:inherit'></div><div id='initial' style='align-content:initial'></div><div id='unset' style='align-content:unset'></div><div id='omitted'></div><div id='source-inherit' style='align-content:flex-end;align-content:inherit'></div><div id='source-value' style='align-content:inherit;align-content:flex-end'></div><div id='important-inherit' style='align-content:flex-end'></div><div id='important-value' style='align-content:inherit'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let align_content = |id| styles.get(node_with_id(&document, id)).align_content;

        assert_eq!(align_content("root"), AlignContent::Stretch);
        assert_eq!(align_content("inherit"), AlignContent::Center);
        assert_eq!(align_content("initial"), AlignContent::Stretch);
        assert_eq!(align_content("unset"), AlignContent::Stretch);
        assert_eq!(align_content("omitted"), AlignContent::Stretch);
        assert_eq!(align_content("source-inherit"), AlignContent::Center);
        assert_eq!(align_content("source-value"), AlignContent::FlexEnd);
        assert_eq!(align_content("important-inherit"), AlignContent::Center);
        assert_eq!(align_content("important-value"), AlignContent::FlexEnd);
    }

    #[test]
    fn flex_gap_shorthand_and_longhands_follow_cascade_order() {
        let document = parse(
            "<style>.row{gap:4px 9px;column-gap:11px;gap:7px;row-gap:3px}#important{row-gap:75%!important}</style><div id='row' class='row' style='column-gap:13px'><span id='child'></span></div><div id='normal' style='gap:normal'></div><div id='percentage' style='gap:25% 50%;column-gap:60%'></div><div id='important' style='row-gap:10%'></div><div id='parent' style='gap:20%'><span id='percent-child'></span></div><div id='default'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let node_with_id = |id| {
            document
                .node_ids()
                .find(|node_id| {
                    matches!(document.node(*node_id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == id))
                })
                .unwrap()
        };

        let row = styles.get(node_with_id("row"));
        assert_eq!(row.row_gap, LengthPercentage::Length(3.0));
        assert_eq!(row.column_gap, LengthPercentage::Length(13.0));

        let child = styles.get(node_with_id("child"));
        assert_eq!(child.row_gap, LengthPercentage::Length(0.0));
        assert_eq!(child.column_gap, LengthPercentage::Length(0.0));

        let normal = styles.get(node_with_id("normal"));
        assert_eq!(normal.row_gap, LengthPercentage::Length(0.0));
        assert_eq!(normal.column_gap, LengthPercentage::Length(0.0));

        let percentage = styles.get(node_with_id("percentage"));
        assert_eq!(percentage.row_gap, LengthPercentage::Percentage(25.0));
        assert_eq!(percentage.column_gap, LengthPercentage::Percentage(60.0));

        let important = styles.get(node_with_id("important"));
        assert_eq!(important.row_gap, LengthPercentage::Percentage(75.0));

        let percent_child = styles.get(node_with_id("percent-child"));
        assert_eq!(percent_child.row_gap, LengthPercentage::Length(0.0));
        assert_eq!(percent_child.column_gap, LengthPercentage::Length(0.0));

        let default = styles.get(node_with_id("default"));
        assert_eq!(default.row_gap, LengthPercentage::Length(0.0));
        assert_eq!(default.column_gap, LengthPercentage::Length(0.0));
    }

    #[test]
    fn font_relative_flex_gaps_use_final_element_and_root_font_sizes() {
        let document = parse(
            "<style>#important{gap:2em!important}#important-after{gap:2em}#calc-important{row-gap:calc(2em)!important}#calc-important-after{row-gap:calc(2em)}</style><html id='root' style='font-size:20px;gap:1em 2rem'><body><div id='before' style='gap:1em 2rem;font-size:10px'></div><div id='after' style='font-size:30px;gap:1em 2rem'></div><div id='longhands' style='font-size:10px;row-gap:2em;column-gap:3rem'></div><div id='mixed' style='font-size:10px;gap:10% 2em'></div><div id='important' style='font-size:10px;gap:3em'></div><div id='important-after' style='font-size:10px;gap:3em!important'></div><div id='overflow' style='font-size:3e38px;row-gap:5px;row-gap:2em'></div><div id='overflow-shorthand' style='font-size:3e38px;row-gap:5px;column-gap:6px;gap:2em 1rem'></div><div id='negative' style='row-gap:4px;row-gap:-1em'></div><div id='calc-root' style='gap:calc(1em + 2rem + 3px) calc(1rem + 4px)'></div><div id='calc-before' style='gap:calc(1em + 2rem + 3px);font-size:10px'></div><div id='calc-after' style='font-size:30px;gap:calc(1em + 2px) calc(2rem + 4px)'></div><div id='calc-longhands' style='font-size:10px;row-gap:calc(2em + 1px);column-gap:calc(1rem - 4px)'></div><div id='calc-important' style='font-size:10px;row-gap:calc(3em + 2px)'></div><div id='calc-important-after' style='font-size:10px;row-gap:calc(3em)!important'></div><div id='calc-overflow' style='font-size:3e38px;row-gap:5px;row-gap:calc(2em + 2px)'></div><div id='calc-overflow-shorthand' style='font-size:3e38px;row-gap:5px;column-gap:6px;gap:calc(2em + 2px) calc(1rem + 4px)'></div><div id='calc-negative' style='font-size:10px;row-gap:4px;row-gap:calc(1em - 100px)'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let gap = |id| {
            let style = styles.get(node_with_id(&document, id));
            (style.row_gap, style.column_gap)
        };

        assert_eq!(
            gap("root"),
            (
                LengthPercentage::Length(20.0),
                LengthPercentage::Length(40.0)
            )
        );
        assert_eq!(
            gap("before"),
            (
                LengthPercentage::Length(10.0),
                LengthPercentage::Length(40.0)
            )
        );
        assert_eq!(
            gap("after"),
            (
                LengthPercentage::Length(30.0),
                LengthPercentage::Length(40.0)
            )
        );
        assert_eq!(
            gap("longhands"),
            (
                LengthPercentage::Length(20.0),
                LengthPercentage::Length(60.0)
            )
        );
        assert_eq!(
            gap("mixed"),
            (
                LengthPercentage::Percentage(10.0),
                LengthPercentage::Length(20.0)
            )
        );
        assert_eq!(
            gap("important"),
            (
                LengthPercentage::Length(20.0),
                LengthPercentage::Length(20.0)
            )
        );
        assert_eq!(
            gap("important-after"),
            (
                LengthPercentage::Length(30.0),
                LengthPercentage::Length(30.0)
            )
        );
        assert_eq!(gap("overflow").0, LengthPercentage::Length(5.0));
        assert_eq!(
            gap("overflow-shorthand"),
            (LengthPercentage::Length(5.0), LengthPercentage::Length(6.0))
        );
        assert_eq!(gap("negative").0, LengthPercentage::Length(4.0));
        assert_eq!(
            gap("calc-root"),
            (
                LengthPercentage::Length(63.0),
                LengthPercentage::Length(24.0)
            )
        );
        assert_eq!(
            gap("calc-before"),
            (
                LengthPercentage::Length(53.0),
                LengthPercentage::Length(53.0)
            )
        );
        assert_eq!(
            gap("calc-after"),
            (
                LengthPercentage::Length(32.0),
                LengthPercentage::Length(44.0)
            )
        );
        assert_eq!(
            gap("calc-longhands"),
            (
                LengthPercentage::Length(21.0),
                LengthPercentage::Length(16.0)
            )
        );
        assert_eq!(gap("calc-important").0, LengthPercentage::Length(20.0));
        assert_eq!(
            gap("calc-important-after").0,
            LengthPercentage::Length(30.0)
        );
        assert_eq!(gap("calc-overflow").0, LengthPercentage::Length(5.0));
        assert_eq!(
            gap("calc-overflow-shorthand"),
            (LengthPercentage::Length(5.0), LengthPercentage::Length(6.0))
        );
        assert_eq!(gap("calc-negative").0, LengthPercentage::Length(4.0));
    }

    #[test]
    fn hidden_head_does_not_enter_layout() {
        let document = parse("<head><title>x</title></head><body><p>y</p></body>").unwrap();
        let styles = compute_styles(&document);
        let html = document.children(document.root()).next().unwrap();
        let head = document.children(html).next().unwrap();
        assert_eq!(styles.get(head).display, Display::None);
        assert_eq!(styles.memory_stats().record_count, document.len());
        assert!(
            styles.memory_stats().record_buffer_capacity_bytes
                >= styles.memory_stats().record_count * std::mem::size_of::<super::ComputedStyle>()
        );
    }

    #[test]
    fn canvas_background_propagates_body_color_when_root_is_transparent() {
        let document =
            parse("<style>body { background-color: #123456; }</style><p>content</p>").unwrap();
        let styles = compute_styles(&document);
        let body = document
            .node_ids()
            .find(|id| {
                matches!(document.node(*id).map(|node| node.kind()),
                Some(NodeKind::Element(element)) if &*element.tag_name == "body")
            })
            .unwrap();

        assert_eq!(
            styles.canvas_background(&document),
            CanvasBackground {
                color: super::Color::rgb(18, 52, 86),
                source: Some(body),
            }
        );
    }

    #[test]
    fn canvas_background_prefers_root_and_uses_surface_color_for_hidden_body() {
        let document = parse(
            "<style>html { background-color: #123456; } body { background-color: red; }</style><p>x</p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let html = document
            .node_ids()
            .find(|id| {
                matches!(document.node(*id).map(|node| node.kind()),
                Some(NodeKind::Element(element)) if &*element.tag_name == "html")
            })
            .unwrap();
        assert_eq!(
            styles.canvas_background(&document),
            CanvasBackground {
                color: super::Color::rgb(18, 52, 86),
                source: Some(html),
            }
        );

        let hidden_body =
            parse("<style>body { display: none; background-color: red; }</style><p>x</p>").unwrap();
        assert_eq!(
            compute_styles(&hidden_body).canvas_background(&hidden_body),
            CanvasBackground::default()
        );
    }

    #[test]
    fn visibility_hidden_body_still_propagates_its_background_to_the_canvas() {
        let document =
            parse("<style>body { visibility: hidden; background-color: red; }</style><p>x</p>")
                .unwrap();
        let styles = compute_styles(&document);
        let body = document
            .node_ids()
            .find(|id| {
                matches!(document.node(*id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "body")
            })
            .unwrap();

        assert_eq!(
            styles.canvas_background(&document),
            CanvasBackground {
                color: super::Color::rgb(255, 0, 0),
                source: Some(body),
            }
        );
    }

    #[test]
    fn traversal_visits_each_node_once_semantically() {
        let document = parse("<div>a</div><p><small>b</small></p><span>c</span>").unwrap();
        let styles = compute_styles(&document);
        assert_eq!(styles.len(), document.len());
        for node in document.node_ids() {
            let _ = styles.get(node);
        }
    }

    #[test]
    fn emphasis_and_small_text_styles_propagate_to_descendants() {
        let document =
            parse("<strong><em>both</em></strong><b>bold</b><i>italic</i><small>small</small>")
                .unwrap();
        let styles = compute_styles(&document);
        let mut strong = false;
        let mut emphasis = false;
        let mut bold = false;
        let mut italic = false;
        let mut small = false;

        for id in document.node_ids() {
            let Some(node) = document.node(id) else {
                continue;
            };
            match node.kind() {
                NodeKind::Element(element) if &*element.tag_name == "strong" => {
                    strong = styles.get(id).font_weight == 700;
                }
                NodeKind::Element(element) if &*element.tag_name == "em" => {
                    emphasis = styles.get(id).font_weight == 700 && styles.get(id).italic;
                }
                NodeKind::Element(element) if &*element.tag_name == "b" => {
                    bold = styles.get(id).font_weight == 700;
                }
                NodeKind::Element(element) if &*element.tag_name == "i" => {
                    italic = styles.get(id).italic;
                }
                NodeKind::Element(element) if &*element.tag_name == "small" => {
                    small = styles.get(id).font_size == 12.8;
                }
                NodeKind::Text(text) if &**text == "both" => {
                    let style = styles.get(id);
                    assert_eq!(style.font_weight, 700);
                    assert!(style.italic);
                }
                _ => {}
            }
        }

        assert!(strong && emphasis && bold && italic && small);
    }

    #[test]
    fn anchors_with_href_get_default_link_style_and_propagate_decoration() {
        let document =
            parse("<a href=\"/target\"><span>linked</span></a><a id=\"plain\">plain</a>").unwrap();
        let styles = compute_styles(&document);
        let mut linked = false;
        let mut plain = false;

        for id in document.node_ids() {
            let Some(node) = document.node(id) else {
                continue;
            };
            let NodeKind::Text(text) = node.kind() else {
                continue;
            };
            let style = styles.get(id);
            match &**text {
                "linked" => {
                    linked = style.color == super::Color::rgb(0, 0, 238)
                        && style.text_decoration_line == TextDecorationLine::Underline;
                }
                "plain" => {
                    plain = style.color == super::Color::BLACK
                        && style.text_decoration_line == TextDecorationLine::None;
                }
                _ => {}
            }
        }

        assert!(linked);
        assert!(plain);
    }

    #[test]
    fn text_decoration_cascades_and_propagates_without_clearing_ancestors() {
        let document = parse(
            "<style>#link { text-decoration-line:none } #decorated { text-decoration:underline } #shorthand { color:red; text-decoration: blue double underline } #ancestor { text-decoration:underline } #important { text-decoration:underline !important } #cascade { text-decoration:underline red; text-decoration-color:green !important } #cascade { text-decoration-color:blue }</style><a id='link' href='/target'><span id='link-child'>link</span></a><span id='decorated'><b id='decorated-child'>decorated</b></span><span id='shorthand'>shorthand</span><a id='ancestor' href='/ancestor'><span id='descendant-none' style='text-decoration:none'>inherited</span></a><span id='important' style='text-decoration:none'>important</span><span id='colored' style='text-decoration:underline;color:red;text-decoration-color:green'><span id='colored-child' style='color:blue'>colored</span></span><span id='current' style='text-decoration-color:red;color:blue;text-decoration:underline currentColor'>current</span><span id='cascade' style='color:blue'>cascade</span><span id='reset-color' style='color:blue;text-decoration-color:red;text-decoration:underline'>reset color</span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let decoration_line = |target: &str| {
            styles
                .get(node_with_id(&document, target))
                .text_decoration_line
        };

        assert_eq!(decoration_line("link"), TextDecorationLine::None);
        assert_eq!(decoration_line("link-child"), TextDecorationLine::None);
        assert_eq!(decoration_line("decorated"), TextDecorationLine::Underline);
        assert_eq!(
            decoration_line("decorated-child"),
            TextDecorationLine::Underline
        );
        let shorthand = styles.get(node_with_id(&document, "shorthand"));
        assert_eq!(
            shorthand.text_decoration_line,
            TextDecorationLine::Underline
        );
        assert_eq!(shorthand.text_decoration_style, TextDecorationStyle::Double);
        assert_eq!(
            shorthand.text_decoration_color,
            super::Color::rgb(0, 0, 255)
        );
        assert_eq!(decoration_line("ancestor"), TextDecorationLine::Underline);
        assert_eq!(
            decoration_line("descendant-none"),
            TextDecorationLine::Underline
        );
        assert_eq!(decoration_line("important"), TextDecorationLine::Underline);
        let colored = styles.get(node_with_id(&document, "colored"));
        let colored_child = styles.get(node_with_id(&document, "colored-child"));
        assert_eq!(colored.color, super::Color::rgb(255, 0, 0));
        assert_eq!(colored_child.color, super::Color::rgb(0, 0, 255));
        assert_eq!(
            colored_child.text_decoration_line,
            TextDecorationLine::Underline
        );
        assert_eq!(colored.text_decoration_color, super::Color::rgb(0, 128, 0));
        assert_eq!(
            colored_child.text_decoration_color,
            colored.text_decoration_color
        );
        let current = styles.get(node_with_id(&document, "current"));
        assert_eq!(current.color, super::Color::rgb(0, 0, 255));
        assert_eq!(current.text_decoration_color, current.color);
        let cascade = styles.get(node_with_id(&document, "cascade"));
        assert_eq!(cascade.text_decoration_color, super::Color::rgb(0, 128, 0));
        let reset_color = styles.get(node_with_id(&document, "reset-color"));
        assert_eq!(reset_color.text_decoration_color, reset_color.color);
    }

    #[test]
    fn text_decoration_overline_keeps_its_origin_for_descendants() {
        let document = parse(
            "<span id='origin' style='color:red;text-decoration:overline double'><span id='child' style='color:blue;text-decoration:line-through;text-decoration-color:green'>over</span></span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let origin = styles.get(node_with_id(&document, "origin"));
        let child = styles.get(node_with_id(&document, "child"));

        assert_eq!(origin.text_decoration_line, TextDecorationLine::Overline);
        assert_eq!(child.text_decoration_line, TextDecorationLine::Overline);
        assert_eq!(origin.text_decoration_style, TextDecorationStyle::Double);
        assert_eq!(child.text_decoration_style, TextDecorationStyle::Double);
        assert_eq!(origin.text_decoration_color, super::Color::rgb(255, 0, 0));
        assert_eq!(child.text_decoration_color, origin.text_decoration_color);
    }

    #[test]
    fn combined_text_decoration_lines_propagate_with_their_origin() {
        let document = parse(
            "<span id='origin' style='color:red;text-decoration:underline overline line-through double'><span id='child' style='color:blue;text-decoration-line:none;text-decoration-style:solid;text-decoration-color:green'>all lines</span></span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let origin = styles.get(node_with_id(&document, "origin"));
        let child = styles.get(node_with_id(&document, "child"));

        assert_eq!(
            origin.text_decoration_line,
            TextDecorationLine::UnderlineOverlineLineThrough
        );
        assert_eq!(
            child.text_decoration_line,
            TextDecorationLine::UnderlineOverlineLineThrough
        );
        assert_eq!(origin.text_decoration_style, TextDecorationStyle::Double);
        assert_eq!(child.text_decoration_style, TextDecorationStyle::Double);
        assert_eq!(origin.text_decoration_color, super::Color::rgb(255, 0, 0));
        assert_eq!(child.text_decoration_color, origin.text_decoration_color);
    }

    #[test]
    fn text_decoration_style_resets_and_stays_with_its_origin() {
        let document = parse(
            "<style>#important-style { text-decoration-style:double !important } #important-style { text-decoration-style:solid }</style><span id='origin' style='color:red;text-decoration:underline double'><span id='descendant' style='color:blue;text-decoration-style:solid'>origin</span></span><span id='reset-style' style='text-decoration-style:double;text-decoration:underline'>reset</span><span id='line-style' style='text-decoration-line:underline;text-decoration-style:double'>line</span><span id='important-style' style='text-decoration-line:underline'>important</span><span id='non-origin' style='text-decoration-style:double'><span id='non-inherited'>plain</span></span><span id='strike-origin' style='color:red;text-decoration:line-through double;text-decoration-color:green'><span id='strike-child' style='color:blue;text-decoration-style:solid;text-decoration-color:blue'><span id='strike-nested' style='text-decoration:underline'>strike</span></span></span><del id='ua-strike'>default</del><s id='ua-s-strike'>default</s><strike id='ua-strike-element'>default</strike><del id='reset-strike' style='text-decoration-line:none'>reset</del>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let get = |target: &str| styles.get(node_with_id(&document, target));

        assert_eq!(
            get("origin").text_decoration_style,
            TextDecorationStyle::Double
        );
        assert_eq!(
            get("descendant").text_decoration_style,
            TextDecorationStyle::Double
        );
        assert_eq!(
            get("reset-style").text_decoration_style,
            TextDecorationStyle::Solid
        );
        assert_eq!(
            get("line-style").text_decoration_style,
            TextDecorationStyle::Double
        );
        assert_eq!(
            get("important-style").text_decoration_style,
            TextDecorationStyle::Double
        );
        assert_eq!(
            get("non-origin").text_decoration_style,
            TextDecorationStyle::Double
        );
        assert_eq!(
            get("non-inherited").text_decoration_style,
            TextDecorationStyle::Solid
        );
        assert_eq!(
            get("strike-origin").text_decoration_line,
            TextDecorationLine::LineThrough
        );
        assert_eq!(
            get("strike-child").text_decoration_line,
            TextDecorationLine::LineThrough
        );
        assert_eq!(
            get("strike-child").text_decoration_style,
            TextDecorationStyle::Double
        );
        assert_eq!(
            get("strike-child").text_decoration_color,
            Color::rgb(0, 128, 0)
        );
        assert_eq!(
            get("strike-nested").text_decoration_line,
            TextDecorationLine::LineThrough
        );
        assert_eq!(
            get("ua-strike").text_decoration_line,
            TextDecorationLine::LineThrough
        );
        assert_eq!(
            get("ua-s-strike").text_decoration_line,
            TextDecorationLine::LineThrough
        );
        assert_eq!(
            get("ua-strike-element").text_decoration_line,
            TextDecorationLine::LineThrough
        );
        assert_eq!(
            get("reset-strike").text_decoration_line,
            TextDecorationLine::None
        );
    }

    #[test]
    fn link_state_selectors_style_unvisited_anchor_hyperlinks() {
        let document = parse(
            "<style>.target { color: blue; } a:link { color: red; } a:visited { color: green; } a:not(:link) { color: purple; }</style><a id='link' class='target' href=''>linked</a><a id='plain' class='target'>plain</a><span id='non-anchor' class='target' href=''>not a link element</span>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        assert_eq!(
            styles.get(node_with_id(&document, "link")).color,
            Color::rgb(255, 0, 0)
        );
        assert_eq!(
            styles.get(node_with_id(&document, "plain")).color,
            Color::rgb(128, 0, 128)
        );
        assert_eq!(
            styles.get(node_with_id(&document, "non-anchor")).color,
            Color::rgb(0, 0, 255)
        );
    }

    #[test]
    fn cursor_is_inherited_and_author_styles_override_the_link_affordance() {
        let document = parse(
            "<style>.pointer { cursor:pointer; } .default { cursor:default; } #reset { cursor:default; }</style><a id='link' href='/target'><span id='link-child'>linked</span></a><div id='pointer' class='pointer'><span id='pointer-child'>pointer</span></div><div id='default' class='default'><span id='default-child'>default</span></div><a id='reset' href='/target' style='cursor:auto'><span id='reset-child'>reset</span></a>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        assert_eq!(style_for("link").cursor, Cursor::Pointer);
        assert_eq!(style_for("link-child").cursor, Cursor::Pointer);
        assert_eq!(style_for("pointer").cursor, Cursor::Pointer);
        assert_eq!(style_for("pointer-child").cursor, Cursor::Pointer);
        assert_eq!(style_for("default").cursor, Cursor::Default);
        assert_eq!(style_for("default-child").cursor, Cursor::Default);
        assert_eq!(style_for("reset").cursor, Cursor::Auto);
        assert_eq!(style_for("reset-child").cursor, Cursor::Auto);
        assert_eq!(ComputedStyle::default().cursor, Cursor::Auto);
    }

    #[test]
    fn predefined_cursor_values_inherit_and_override_link_defaults() {
        let document = parse(
            "<div id='resize' style='cursor:col-resize'><span id='resize-child'>resize</span></div><a id='zoom' href='/target' style='cursor:zoom-in'>zoom</a>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        assert_eq!(
            styles.get(node_with_id(&document, "resize")).cursor,
            Cursor::ColResize
        );
        assert_eq!(
            styles.get(node_with_id(&document, "resize-child")).cursor,
            Cursor::ColResize
        );
        assert_eq!(
            styles.get(node_with_id(&document, "zoom")).cursor,
            Cursor::ZoomIn
        );
    }

    #[test]
    fn canvas_cursor_uses_root_value_only_when_root_generates_boxes() {
        let visible_root = parse("<html style='cursor:none'><body></body></html>").unwrap();
        let visible_styles = compute_styles(&visible_root);
        assert_eq!(
            visible_styles.canvas_cursor(&visible_root),
            Some(Cursor::None)
        );
        let root = super::root_element(&visible_root).unwrap();
        let body = visible_root.children(root).next().unwrap();
        assert_eq!(visible_styles.get(body).cursor, Cursor::None);

        let hidden_root =
            parse("<html style='visibility:hidden;cursor:none'><body></body></html>").unwrap();
        let hidden_styles = compute_styles(&hidden_root);
        assert_eq!(
            hidden_styles.canvas_cursor(&hidden_root),
            Some(Cursor::None)
        );

        let root_without_box =
            parse("<html style='display:none;cursor:none'><body></body></html>").unwrap();
        let root_without_box_styles = compute_styles(&root_without_box);
        assert_eq!(
            root_without_box_styles.canvas_cursor(&root_without_box),
            None
        );
    }

    #[test]
    fn pointer_events_inherits_and_author_declarations_override_with_cascade_order() {
        let document = parse(
            "<style>#important { pointer-events:none !important } #important { pointer-events:auto }</style><div id='origin' style='pointer-events:none'><span id='inherited'>inherited</span><b id='override' style='pointer-events:auto'>override</b><i id='invalid' style='pointer-events:bounding-box'>invalid</i></div><div id='important' style='pointer-events:auto'>important</div><p id='default'>default</p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        assert_eq!(style_for("origin").pointer_events, PointerEvents::None);
        assert_eq!(style_for("inherited").pointer_events, PointerEvents::None);
        assert_eq!(style_for("override").pointer_events, PointerEvents::Auto);
        assert_eq!(style_for("invalid").pointer_events, PointerEvents::None);
        assert_eq!(style_for("important").pointer_events, PointerEvents::None);
        assert_eq!(style_for("default").pointer_events, PointerEvents::Auto);
        assert_eq!(ComputedStyle::default().pointer_events, PointerEvents::Auto);
    }

    #[test]
    fn user_select_auto_uses_parent_none_and_explicit_text_reenables_descendant() {
        let document = parse(
            "<style>#root { user-select:none } #auto { user-select:auto } #text { user-select:text } #important { user-select:text !important; user-select:none } #invalid { user-select:text; user-select:all }</style><main id='root'><span id='auto'><b id='blocked'></b></span><span id='text'><b id='enabled'></b></span><span id='important'><b id='important-child'></b></span><span id='invalid'></span></main>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |id| styles.get(node_with_id(&document, id)).user_select;

        assert_eq!(ComputedStyle::default().user_select, UserSelect::Auto);
        assert_eq!(style_for("root"), UserSelect::None);
        assert_eq!(style_for("auto"), UserSelect::None);
        assert_eq!(style_for("blocked"), UserSelect::None);
        assert_eq!(style_for("text"), UserSelect::Text);
        assert_eq!(style_for("enabled"), UserSelect::Text);
        assert_eq!(style_for("important"), UserSelect::Text);
        assert_eq!(style_for("important-child"), UserSelect::Text);
        assert_eq!(style_for("invalid"), UserSelect::Text);
    }

    #[test]
    fn scrollbar_styles_preserve_inheritance_and_sparse_overrides() {
        let document = parse(
            r#"<html id="root" style="scrollbar-color:#102030 #f0e0d0;scrollbar-width:thin"><body id="body"><section id="container" style="scrollbar-width:none"><span id="inherited"></span><b id="reset" style="scrollbar-color:auto"></b><i id="current" style="scrollbar-color:currentColor #fafafa;color:#123456"></i><em id="width-reset" style="scrollbar-width:auto"></em><strong id="width-inherit" style="scrollbar-width:thin;scrollbar-width:inherit"></strong><strong id="width-unset" style="scrollbar-width:unset"></strong><strong id="width-initial" style="scrollbar-width:initial"></strong><strong id="width-revert" style="scrollbar-width:revert"></strong><strong id="width-revert-layer" style="scrollbar-width:thin;scrollbar-width:revert-layer"></strong><mark id="color-inherit" style="scrollbar-color:red blue;scrollbar-color:inherit"></mark><mark id="color-unset" style="scrollbar-color:unset"></mark><mark id="color-initial" style="scrollbar-color:initial"></mark><mark id="color-revert" style="scrollbar-color:revert"></mark><mark id="color-revert-layer" style="scrollbar-color:red blue;scrollbar-color:revert-layer"></mark></section><aside id="current-parent" style="color:#ff0000;scrollbar-color:currentColor #0000ff"><span id="current-child" style="color:#008000"></span></aside><p id="default"></p></body></html>"#,
        )
        .unwrap();
        let styles = compute_styles(&document);
        let scrollbar_style =
            |id: &str| styles.scrollbar_style(&document, node_with_id(&document, id));
        let root_color = ScrollbarColor::Explicit {
            thumb: Color::rgb(0x10, 0x20, 0x30),
            track: Color::rgb(0xf0, 0xe0, 0xd0),
        };

        assert_eq!(
            scrollbar_style("root"),
            ScrollbarStyle {
                width: ScrollbarWidth::Thin,
                color: root_color,
            }
        );
        assert_eq!(
            scrollbar_style("body"),
            ScrollbarStyle {
                width: ScrollbarWidth::Auto,
                color: root_color,
            }
        );
        assert_eq!(
            scrollbar_style("container"),
            ScrollbarStyle {
                width: ScrollbarWidth::None,
                color: root_color,
            }
        );
        assert_eq!(
            scrollbar_style("inherited"),
            ScrollbarStyle {
                width: ScrollbarWidth::Auto,
                color: root_color,
            }
        );
        assert_eq!(
            scrollbar_style("reset"),
            ScrollbarStyle {
                width: ScrollbarWidth::Auto,
                color: ScrollbarColor::Auto,
            }
        );
        assert_eq!(
            scrollbar_style("current"),
            ScrollbarStyle {
                width: ScrollbarWidth::Auto,
                color: ScrollbarColor::Explicit {
                    thumb: Color::rgb(0x12, 0x34, 0x56),
                    track: Color::rgb(0xfa, 0xfa, 0xfa),
                },
            }
        );
        assert_eq!(scrollbar_style("width-inherit").width, ScrollbarWidth::None);
        for id in ["width-unset", "width-initial", "width-revert"] {
            assert_eq!(scrollbar_style(id).width, ScrollbarWidth::Auto, "{id}");
        }
        assert_eq!(
            scrollbar_style("width-revert-layer").width,
            ScrollbarWidth::Thin
        );
        for id in ["color-inherit", "color-unset"] {
            assert_eq!(scrollbar_style(id).color, root_color, "{id}");
        }
        for id in ["color-initial", "color-revert"] {
            assert_eq!(scrollbar_style(id).color, ScrollbarColor::Auto, "{id}");
        }
        assert_eq!(
            scrollbar_style("color-revert-layer").color,
            ScrollbarColor::Explicit {
                thumb: Color::rgb(0xff, 0x00, 0x00),
                track: Color::rgb(0x00, 0x00, 0xff),
            }
        );
        assert_eq!(
            scrollbar_style("current-parent").color,
            ScrollbarColor::Explicit {
                thumb: Color::rgb(0xff, 0x00, 0x00),
                track: Color::rgb(0x00, 0x00, 0xff),
            }
        );
        assert_eq!(
            scrollbar_style("current-child").color,
            ScrollbarColor::Explicit {
                thumb: Color::rgb(0x00, 0x80, 0x00),
                track: Color::rgb(0x00, 0x00, 0xff),
            }
        );
        assert_eq!(scrollbar_style("width-reset").width, ScrollbarWidth::Auto);
        assert_eq!(
            scrollbar_style("default"),
            ScrollbarStyle {
                width: ScrollbarWidth::Auto,
                color: root_color,
            }
        );

        let memory = styles.memory_stats();
        assert_eq!(memory.scrollbar_override_count, 10);
        assert_eq!(
            memory.scrollbar_override_buffer_capacity_bytes,
            styles.scrollbar_overrides.capacity()
                * std::mem::size_of::<super::ScrollbarStyleOverride>()
        );

        let default_document = parse("<p id='plain'>plain</p>").unwrap();
        let default_styles = compute_styles(&default_document);
        assert_eq!(
            default_styles
                .memory_stats()
                .scrollbar_override_buffer_capacity_bytes,
            0
        );
        assert_eq!(
            default_styles
                .scrollbar_style(&default_document, node_with_id(&default_document, "plain")),
            ScrollbarStyle::default()
        );
    }

    #[test]
    fn overscroll_behavior_is_non_inherited_cascaded_and_sparse() {
        let document = parse(
            r#"<html id="root" style="overscroll-behavior:contain none"><body><style>#important{overscroll-behavior:none!important}</style><section id="parent" style="overscroll-behavior-x:none;overscroll-behavior:contain auto"><span id="default"></span><span id="inherit" style="overscroll-behavior:inherit"></span><span id="axis-inherit" style="overscroll-behavior-x:inherit;overscroll-behavior-y:initial"></span><span id="ordered" style="overscroll-behavior:contain none;overscroll-behavior-x:auto"></span><span id="invalid" style="overscroll-behavior:none;overscroll-behavior:auto none contain"></span><span id="revert-layer" style="overscroll-behavior:none;overscroll-behavior:contain;overscroll-behavior:revert-layer"></span><span id="important" style="overscroll-behavior:auto"></span><span id="reset" style="overscroll-behavior:none;overscroll-behavior:unset"></span></section></body></html>"#,
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style = |id: &str| styles.overscroll_behavior(&document, node_with_id(&document, id));

        assert_eq!(
            style("root"),
            OverscrollBehaviorAxes {
                x: OverscrollBehavior::Contain,
                y: OverscrollBehavior::None,
            }
        );
        assert_eq!(
            style("parent"),
            OverscrollBehaviorAxes {
                x: OverscrollBehavior::Contain,
                y: OverscrollBehavior::Auto,
            }
        );
        assert_eq!(style("default"), OverscrollBehaviorAxes::default());
        assert_eq!(style("inherit"), style("parent"));
        assert_eq!(style("axis-inherit"), style("parent"));
        assert_eq!(
            style("ordered"),
            OverscrollBehaviorAxes {
                x: OverscrollBehavior::Auto,
                y: OverscrollBehavior::None,
            }
        );
        assert_eq!(
            style("invalid"),
            OverscrollBehaviorAxes {
                x: OverscrollBehavior::None,
                y: OverscrollBehavior::None,
            }
        );
        assert_eq!(
            style("revert-layer"),
            OverscrollBehaviorAxes {
                x: OverscrollBehavior::Contain,
                y: OverscrollBehavior::Contain,
            }
        );
        assert_eq!(
            style("important"),
            OverscrollBehaviorAxes {
                x: OverscrollBehavior::None,
                y: OverscrollBehavior::None,
            }
        );
        assert_eq!(style("reset"), OverscrollBehaviorAxes::default());

        let memory = styles.memory_stats();
        assert_eq!(memory.overscroll_override_count, 8);
        assert_eq!(
            memory.overscroll_override_buffer_capacity_bytes,
            styles.overscroll_overrides.capacity()
                * std::mem::size_of::<super::OverscrollBehaviorOverride>()
        );

        let default_document = parse("<p id='plain'>plain</p>").unwrap();
        let default_styles = compute_styles(&default_document);
        assert_eq!(
            default_styles
                .memory_stats()
                .overscroll_override_buffer_capacity_bytes,
            0
        );
        assert_eq!(
            default_styles
                .overscroll_behavior(&default_document, node_with_id(&default_document, "plain")),
            OverscrollBehaviorAxes::default()
        );
    }

    #[test]
    fn text_control_user_agent_style_is_limited_and_author_overridable() {
        let document = parse(
            "<input id='default'><input id='invalid' type='unknown'><input id='search' type='SEARCH'><input id='styled' style='background-color:transparent;border-style:none;padding:0;cursor:default'><input id='reset' type='reset'><input id='reset-styled' type='reset' style='background-color:transparent;border-style:none;padding:0;cursor:default'><input id='button' type='button'><input id='button-styled' type='button' style='background-color:transparent;border-style:none;padding:0;cursor:default'><textarea id='textarea-default'></textarea><textarea id='textarea-styled' style='background-color:transparent;border-style:none;padding:0;cursor:default'></textarea>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        for id in ["default", "invalid", "textarea-default"] {
            let style = style_for(id);
            assert_eq!(style.background, Color::rgb(255, 255, 255));
            assert_eq!(style.border.styles, [BorderStyle::Solid; 4]);
            assert_eq!(style.border.used_widths(), [1.0; 4]);
            assert_eq!(style.padding_left, 2.0);
            assert_eq!(style.cursor, Cursor::Text);
        }
        let reset = style_for("reset");
        assert_eq!(reset.background, Color::rgb(255, 255, 255));
        assert_eq!(reset.border.styles, [BorderStyle::Solid; 4]);
        assert_eq!(reset.border.used_widths(), [1.0; 4]);
        assert_eq!(reset.padding_left, 2.0);
        assert_eq!(reset.cursor, Cursor::Pointer);
        let button = style_for("button");
        assert_eq!(button.background, Color::rgb(255, 255, 255));
        assert_eq!(button.border.styles, [BorderStyle::Solid; 4]);
        assert_eq!(button.border.used_widths(), [1.0; 4]);
        assert_eq!(button.padding_left, 2.0);
        assert_eq!(button.cursor, Cursor::Pointer);
        let search = style_for("search");
        assert_eq!(search.background, Color::TRANSPARENT);
        assert_eq!(search.border.styles, [BorderStyle::None; 4]);
        assert_eq!(search.padding_left, 0.0);

        let styled = style_for("styled");
        assert_eq!(styled.background, Color::TRANSPARENT);
        assert_eq!(styled.border.styles, [BorderStyle::None; 4]);
        assert_eq!(styled.padding_left, 0.0);
        assert_eq!(styled.cursor, Cursor::Default);

        let reset_styled = style_for("reset-styled");
        assert_eq!(reset_styled.background, Color::TRANSPARENT);
        assert_eq!(reset_styled.border.styles, [BorderStyle::None; 4]);
        assert_eq!(reset_styled.padding_left, 0.0);
        assert_eq!(reset_styled.cursor, Cursor::Default);

        let button_styled = style_for("button-styled");
        assert_eq!(button_styled.background, Color::TRANSPARENT);
        assert_eq!(button_styled.border.styles, [BorderStyle::None; 4]);
        assert_eq!(button_styled.padding_left, 0.0);
        assert_eq!(button_styled.cursor, Cursor::Default);

        let textarea_styled = style_for("textarea-styled");
        assert_eq!(textarea_styled.background, Color::TRANSPARENT);
        assert_eq!(textarea_styled.border.styles, [BorderStyle::None; 4]);
        assert_eq!(textarea_styled.padding_left, 0.0);
        assert_eq!(textarea_styled.cursor, Cursor::Default);
    }

    #[test]
    fn details_summary_styles_and_closed_content_follow_the_open_attribute() {
        let document = parse(
            "<style>#closed-content { display:block }</style><details id='closed'><summary id='closed-summary'>Closed</summary><div id='closed-content'>Hidden</div><summary id='later-summary'>Later</summary></details><details id='open' open><summary id='open-summary'>Open</summary><div id='open-content'><span id='open-text'>Visible</span></div></details>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |id| styles.get(node_with_id(&document, id));
        let hidden_text = document
            .children(node_with_id(&document, "closed-content"))
            .next()
            .unwrap();

        assert_eq!(style_for("closed").display, Display::Block);
        assert_eq!(style_for("open").display, Display::Block);
        assert_eq!(style_for("closed-summary").display, Display::Block);
        assert_eq!(style_for("closed-summary").cursor, Cursor::Pointer);
        assert_eq!(style_for("open-summary").cursor, Cursor::Pointer);
        assert_eq!(style_for("later-summary").cursor, Cursor::Auto);
        assert_eq!(style_for("closed-content").display, Display::None);
        assert_eq!(styles.get(hidden_text).display, Display::None);
        assert_eq!(style_for("open-content").display, Display::Block);
        assert_eq!(style_for("open-text").display, Display::Inline);
    }

    #[test]
    fn overflow_is_non_inherited_and_defaults_to_visible() {
        let document = parse(
            "<div id='hidden' style='overflow:hidden'><span id='child'>text</span></div><div id='clip' style='overflow:clip'><span id='clip-child'>text</span></div><div id='visible' style='overflow:visible'><span id='visible-child'>text</span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        assert_eq!(style_for("hidden").overflow_x, Overflow::Hidden);
        assert_eq!(style_for("hidden").overflow_y, Overflow::Hidden);
        assert_eq!(style_for("child").overflow_x, Overflow::Visible);
        assert_eq!(style_for("child").overflow_y, Overflow::Visible);
        assert_eq!(style_for("clip").overflow_x, Overflow::Clip);
        assert_eq!(style_for("clip").overflow_y, Overflow::Clip);
        assert_eq!(style_for("clip-child").overflow_x, Overflow::Visible);
        assert_eq!(style_for("clip-child").overflow_y, Overflow::Visible);
        assert_eq!(style_for("visible").overflow_x, Overflow::Visible);
        assert_eq!(style_for("visible").overflow_y, Overflow::Visible);
        assert_eq!(style_for("visible-child").overflow_x, Overflow::Visible);
        assert_eq!(style_for("visible-child").overflow_y, Overflow::Visible);
        assert_eq!(ComputedStyle::default().overflow_x, Overflow::Visible);
        assert_eq!(ComputedStyle::default().overflow_y, Overflow::Visible);
    }

    #[test]
    fn overflow_axis_cascade_and_cross_axis_computed_values_match_css_rules() {
        let document = parse(
            "<div id='auto' style='overflow:auto'></div><div id='two' style='overflow:hidden clip'></div><div id='x-visible' style='overflow-x:visible;overflow-y:scroll'></div><div id='x-clip' style='overflow-x:clip;overflow-y:auto'></div><div id='y-clip' style='overflow-x:visible;overflow-y:clip'></div><div id='override-x' style='overflow:hidden;overflow-x:auto'></div><div id='override-y' style='overflow-x:scroll;overflow-y:visible'></div><div id='shorthand-wins' style='overflow-x:clip;overflow:scroll'></div><div id='child-parent' style='overflow:scroll'><span id='child'></span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        assert_eq!(
            (style_for("auto").overflow_x, style_for("auto").overflow_y),
            (Overflow::Auto, Overflow::Auto)
        );
        assert_eq!(
            (style_for("two").overflow_x, style_for("two").overflow_y),
            (Overflow::Hidden, Overflow::Hidden)
        );
        assert_eq!(
            (
                style_for("x-visible").overflow_x,
                style_for("x-visible").overflow_y,
            ),
            (Overflow::Auto, Overflow::Scroll)
        );
        assert_eq!(
            (
                style_for("x-clip").overflow_x,
                style_for("x-clip").overflow_y
            ),
            (Overflow::Hidden, Overflow::Auto)
        );
        assert_eq!(
            (
                style_for("y-clip").overflow_x,
                style_for("y-clip").overflow_y
            ),
            (Overflow::Visible, Overflow::Clip)
        );
        assert_eq!(
            (
                style_for("override-x").overflow_x,
                style_for("override-x").overflow_y,
            ),
            (Overflow::Auto, Overflow::Hidden)
        );
        assert_eq!(
            (
                style_for("override-y").overflow_x,
                style_for("override-y").overflow_y,
            ),
            (Overflow::Scroll, Overflow::Auto)
        );
        assert_eq!(
            (
                style_for("shorthand-wins").overflow_x,
                style_for("shorthand-wins").overflow_y,
            ),
            (Overflow::Scroll, Overflow::Scroll)
        );
        assert_eq!(
            (style_for("child").overflow_x, style_for("child").overflow_y),
            (Overflow::Visible, Overflow::Visible)
        );
    }

    #[test]
    fn viewport_overflow_uses_the_root_or_first_displayed_body() {
        let body_document = parse(
            "<html id='root' style='overflow:visible'><body id='body' style='overflow-x:hidden;overflow-y:scroll'></body></html>",
        )
        .unwrap();
        let body_styles = compute_styles(&body_document);
        let body_overflow = body_styles.viewport_overflow(&body_document);
        assert_eq!(
            body_overflow.source,
            Some(node_with_id(&body_document, "body"))
        );
        assert_eq!(body_overflow.x, Overflow::Hidden);
        assert_eq!(body_overflow.y, Overflow::Scroll);

        let root_document = parse(
            "<html id='root' style='overflow:clip auto'><body id='body' style='overflow:scroll'></body></html>",
        )
        .unwrap();
        let root_styles = compute_styles(&root_document);
        let root_overflow = root_styles.viewport_overflow(&root_document);
        assert_eq!(
            root_overflow.source,
            Some(node_with_id(&root_document, "root"))
        );
        assert_eq!(root_overflow.x, Overflow::Hidden);
        assert_eq!(root_overflow.y, Overflow::Auto);
    }

    #[test]
    fn viewport_overflow_maps_visible_and_clip_and_ignores_hidden_elements() {
        let document = parse(
            "<html id='root' style='overflow:visible'><body id='hidden' style='display:none;overflow:scroll'></body><body id='body' style='overflow:clip visible'></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let overflow = styles.viewport_overflow(&document);
        assert_eq!(overflow.source, Some(node_with_id(&document, "body")));
        assert_eq!(overflow.x, Overflow::Hidden);
        assert_eq!(overflow.y, Overflow::Auto);

        let hidden_root =
            parse("<html id='root' style='display:none;overflow:hidden'></html>").unwrap();
        let hidden_root_styles = compute_styles(&hidden_root);
        assert_eq!(
            hidden_root_styles.viewport_overflow(&hidden_root),
            super::ViewportOverflow::default()
        );
    }

    #[test]
    fn visibility_inherits_and_visible_descendants_can_override_hidden() {
        let document = parse(
            "<div id='hidden' style='visibility:hidden'><span id='child'>hidden</span><span id='override' style='visibility:visible'>visible</span></div><div id='default'>default</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        assert_eq!(style_for("hidden").visibility, Visibility::Hidden);
        assert_eq!(style_for("child").visibility, Visibility::Hidden);
        assert_eq!(style_for("override").visibility, Visibility::Visible);
        assert_eq!(style_for("default").visibility, Visibility::Visible);
        assert_eq!(ComputedStyle::default().visibility, Visibility::Visible);
    }

    #[test]
    fn author_styles_extract_cascade_and_inherit_supported_properties() {
        let document = parse(
            "<style>body { color: navy; } p { color: blue; } .note { color: green; font-size: 20px; } .note { color: red; font-weight: bold; font-style: italic; } #target { color: #123456; } p.note { background-color: #abc; }</style><p id='target' class='note other'><span>text</span></p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let mut paragraph = None;
        let mut text = None;
        for id in document.node_ids() {
            let Some(node) = document.node(id) else {
                continue;
            };
            match node.kind() {
                NodeKind::Element(element) if &*element.tag_name == "p" => paragraph = Some(id),
                NodeKind::Text(value) if &**value == "text" => text = Some(id),
                _ => {}
            }
        }

        let paragraph = styles.get(paragraph.unwrap());
        assert_eq!(paragraph.color, super::Color::rgb(18, 52, 86));
        assert_eq!(paragraph.background, super::Color::rgb(170, 187, 204));
        assert_eq!(paragraph.font_size, 20.0);
        assert_eq!(paragraph.font_weight, 700);
        assert!(paragraph.italic);

        let text = styles.get(text.unwrap());
        assert_eq!(text.color, paragraph.color);
        assert_eq!(text.font_size, paragraph.font_size);
        assert_eq!(text.font_weight, paragraph.font_weight);
        assert!(text.italic);
    }

    #[test]
    fn font_size_percentages_and_em_resolve_against_the_inherited_parent_size() {
        let document = parse(
            "<style>#root { font-size: 20px; } #percentage { font-size: 150%; } #percentage-child { font-size: 50%; } #em { font-size: 1.25em; } #em-child { font-size: 2em; } #invalid { font-size: -1em; } #priority { font-size: 50% !important; font-size: 2em; } #huge { font-size: 1e38px; } #overflow-em { font-size: 4em; } #overflow-percent { font-size: 1e38%; }</style><div id='root'><span id='percentage'><i id='percentage-child'></i></span><span id='em'><i id='em-child'></i></span><span id='invalid'></span><span id='priority' style='font-size: 200%'></span></div><div id='huge'><span id='overflow-em'></span><span id='overflow-percent'></span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        assert_eq!(
            styles.get(node_with_id(&document, "percentage")).font_size,
            30.0
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "percentage-child"))
                .font_size,
            15.0
        );
        assert_eq!(styles.get(node_with_id(&document, "em")).font_size, 25.0);
        assert_eq!(
            styles.get(node_with_id(&document, "em-child")).font_size,
            50.0
        );
        assert_eq!(
            styles.get(node_with_id(&document, "invalid")).font_size,
            20.0
        );
        assert_eq!(
            styles.get(node_with_id(&document, "priority")).font_size,
            10.0
        );
        assert_eq!(
            styles.get(node_with_id(&document, "overflow-em")).font_size,
            1e38
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "overflow-percent"))
                .font_size,
            1e38
        );
    }

    #[test]
    fn rem_font_sizes_resolve_from_the_root_and_use_the_initial_root_basis() {
        let document = parse(
            "<html id='root'><head><style>#root { font-size: 2rem; } #parent { font-size: 40px; } #rem { font-size: 1.5rem; } #important { font-size: 1rem !important; font-size: 2em; } #negative { font-size: 12px; font-size: -1rem; } #overflow { font-size: 12px; font-size: 1e38rem; }</style></head><body><div id='parent'><span id='rem'></span><span id='important'></span><span id='negative'></span><span id='overflow'></span></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        assert_eq!(styles.get(node_with_id(&document, "root")).font_size, 32.0);
        assert_eq!(
            styles.get(node_with_id(&document, "parent")).font_size,
            40.0
        );
        assert_eq!(styles.get(node_with_id(&document, "rem")).font_size, 48.0);
        assert_eq!(
            styles.get(node_with_id(&document, "important")).font_size,
            32.0
        );
        assert_eq!(
            styles.get(node_with_id(&document, "negative")).font_size,
            12.0
        );
        assert_eq!(
            styles.get(node_with_id(&document, "overflow")).font_size,
            12.0
        );

        let resized_root = parse(
            "<html style='font-size:20px'><body><span id='rem' style='font-size:1.5rem'></span></body></html>",
        )
        .unwrap();
        let resized_styles = compute_styles(&resized_root);
        assert_eq!(
            resized_styles
                .get(node_with_id(&resized_root, "rem"))
                .font_size,
            30.0
        );
    }

    #[test]
    fn rem_margin_and_padding_resolve_from_the_computed_root_font_size() {
        let document = parse(
            "<html id='root' style='margin:1rem 2rem 3rem 4rem;padding:0.5rem 1rem;font-size:2rem'><body id='child' style='font-size:20px;margin:-1rem 2rem;padding:1rem 2rem 3rem 4rem'></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let root = styles.get(node_with_id(&document, "root"));
        let child = styles.get(node_with_id(&document, "child"));

        assert_eq!(root.font_size, 32.0);
        assert_eq!(root.margin_top, 32.0);
        assert_eq!(root.margin_right, 64.0);
        assert_eq!(root.margin_bottom, 96.0);
        assert_eq!(root.margin_left, 128.0);
        assert_eq!(root.padding_top, 16.0);
        assert_eq!(root.padding_right, 32.0);
        assert_eq!(root.padding_bottom, 16.0);
        assert_eq!(root.padding_left, 32.0);

        assert_eq!(child.font_size, 20.0);
        assert_eq!(child.margin_top, -32.0);
        assert_eq!(child.margin_right, 64.0);
        assert_eq!(child.margin_bottom, -32.0);
        assert_eq!(child.margin_left, 64.0);
        assert_eq!(child.padding_top, 32.0);
        assert_eq!(child.padding_right, 64.0);
        assert_eq!(child.padding_bottom, 96.0);
        assert_eq!(child.padding_left, 128.0);
    }

    #[test]
    fn rem_spacing_obeys_cascade_and_keeps_prior_values_on_resolution_overflow() {
        let document = parse(
            "<html style='font-size:20px'><head><style>#cascade { margin-top:1rem; margin-top:12px; margin-left:2rem !important; margin-left:3rem; padding-left:2rem !important; padding-left:3rem } #overflow { margin-left:5px; margin-left:2rem }</style></head><body><div id='cascade'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let cascade = styles.get(node_with_id(&document, "cascade"));

        assert_eq!(cascade.margin_top, 12.0);
        assert_eq!(cascade.margin_left, 40.0);
        assert_eq!(cascade.padding_left, 40.0);

        let overflow_document = parse(
            "<html style='font-size:2e38px'><body id='overflow' style='margin-left:5px;margin-left:2rem'></body></html>",
        )
        .unwrap();
        let overflow_styles = compute_styles(&overflow_document);
        assert_eq!(
            overflow_styles
                .get(node_with_id(&overflow_document, "overflow"))
                .margin_left,
            5.0
        );
    }

    #[test]
    fn em_margin_and_padding_resolve_from_each_elements_computed_font_size() {
        let document = parse(
            "<html id='root' style='margin-top:1em;padding-top:0.5em;font-size:2rem'><body id='child' style='margin:-1em 2em;padding:1em 2em 3em 4em;font-size:20px'></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let root = styles.get(node_with_id(&document, "root"));
        let child = styles.get(node_with_id(&document, "child"));

        assert_eq!(root.font_size, 32.0);
        assert_eq!(root.margin_top, 32.0);
        assert_eq!(root.padding_top, 16.0);
        assert_eq!(child.font_size, 20.0);
        assert_eq!(child.margin_top, -20.0);
        assert_eq!(child.margin_right, 40.0);
        assert_eq!(child.margin_bottom, -20.0);
        assert_eq!(child.margin_left, 40.0);
        assert_eq!(child.padding_top, 20.0);
        assert_eq!(child.padding_right, 40.0);
        assert_eq!(child.padding_bottom, 60.0);
        assert_eq!(child.padding_left, 80.0);
    }

    #[test]
    fn em_spacing_obeys_cascade_and_keeps_prior_values_on_resolution_overflow() {
        let document = parse(
            "<html style='font-size:20px'><head><style>#cascade { font-size:10px; margin-top:1em; margin-top:12px; margin-left:2em !important; margin-left:3em; padding-left:2em !important; padding-left:3em }</style></head><body><div id='cascade'></div><div id='overflow' style='font-size:2e38px;margin-left:5px;margin-left:2em'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let cascade = styles.get(node_with_id(&document, "cascade"));

        assert_eq!(cascade.font_size, 10.0);
        assert_eq!(cascade.margin_top, 12.0);
        assert_eq!(cascade.margin_left, 20.0);
        assert_eq!(cascade.padding_left, 20.0);
        assert_eq!(
            styles.get(node_with_id(&document, "overflow")).margin_left,
            5.0
        );
    }

    #[test]
    fn absolute_font_size_keywords_use_the_medium_scale_and_inherit_as_lengths() {
        let document = parse(
            "<div style='font-size:24px'><span id='xx-small' style='font-size:xx-small'><i id='xx-small-child'></i></span><span id='x-small' style='font-size:x-small'><i id='x-small-child'></i></span><span id='small' style='font-size:small'><i id='small-child'></i></span><span id='medium' style='font-size:medium'><i id='medium-child'></i></span><span id='large' style='font-size:large'><i id='large-child'></i></span><span id='x-large' style='font-size:x-large'><i id='x-large-child'></i></span><span id='xx-large' style='font-size:xx-large'><i id='xx-large-child'></i></span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let expected = [
            ("xx-small", "xx-small-child", 9.6),
            ("x-small", "x-small-child", 12.0),
            ("small", "small-child", 128.0 / 9.0),
            ("medium", "medium-child", 16.0),
            ("large", "large-child", 19.2),
            ("x-large", "x-large-child", 24.0),
            ("xx-large", "xx-large-child", 32.0),
        ];

        for (id, child_id, expected_size) in expected {
            let size = styles.get(node_with_id(&document, id)).font_size;
            let inherited_size = styles.get(node_with_id(&document, child_id)).font_size;
            assert!((size - expected_size).abs() < 0.0001, "{id}: {size}");
            assert_eq!(inherited_size, size, "{child_id}");
        }
    }

    #[test]
    fn relative_font_size_keywords_round_to_the_nearest_entry_and_extrapolate_at_bounds() {
        let document = parse(
            "<div style='font-size:16px'><span id='medium-larger' style='font-size:larger'><i id='medium-larger-child'></i></span><span id='medium-smaller' style='font-size:smaller'></span></div><div style='font-size:18px'><span id='near-large-larger' style='font-size:larger'></span><span id='near-large-smaller' style='font-size:smaller'></span></div><div style='font-size:28px'><span id='tie-larger' style='font-size:larger'></span><span id='tie-smaller' style='font-size:smaller'></span></div><div style='font-size:32px'><span id='upper-larger' style='font-size:larger'></span><span id='upper-smaller' style='font-size:smaller'></span></div><div style='font-size:100px'><span id='beyond-upper-larger' style='font-size:larger'></span><span id='beyond-upper-smaller' style='font-size:smaller'></span></div><div style='font-size:9.6px'><span id='lower-larger' style='font-size:larger'></span><span id='lower-smaller' style='font-size:smaller'></span></div><div style='font-size:0px'><span id='zero-larger' style='font-size:larger'></span><span id='zero-smaller' style='font-size:smaller'></span></div><div style='font-size:3.4028235e38px'><span id='overflow-larger' style='font-size:larger'></span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let expected = [
            ("medium-larger", 19.2),
            ("medium-smaller", 128.0 / 9.0),
            ("near-large-larger", 24.0),
            ("near-large-smaller", 16.0),
            ("tie-larger", 32.0),
            ("tie-smaller", 19.2),
            ("upper-larger", 32.0 * (4.0 / 3.0)),
            ("upper-smaller", 24.0),
            ("beyond-upper-larger", 100.0 * (4.0 / 3.0)),
            ("beyond-upper-smaller", 24.0),
            ("lower-larger", 12.0),
            ("lower-smaller", 9.6 * (4.0 / 5.0)),
            ("zero-larger", 12.0),
            ("zero-smaller", 0.0),
        ];

        for (id, expected_size) in expected {
            let size = styles.get(node_with_id(&document, id)).font_size;
            assert!((size - expected_size).abs() < 0.0001, "{id}: {size}");
        }
        assert_eq!(
            styles
                .get(node_with_id(&document, "medium-larger-child"))
                .font_size,
            19.2
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "overflow-larger"))
                .font_size,
            f32::MAX
        );
    }

    #[test]
    fn font_size_keywords_follow_cascade_order_and_ignore_unsupported_values() {
        let document = parse(
            "<style>#sheet-important { font-size:small !important; } #relative-sheet-important { font-size:smaller !important; } #inline-important { font-size:small !important; }</style><div style='font-size:24px'><span id='source-order' style='font-size:xx-small;font-size:large'></span><span id='important' style='font-size:small !important;font-size:large'></span><span id='sheet-important' style='font-size:xx-large'></span><span id='inline-important' style='font-size:large !important'></span><span id='unsupported' style='font-size:xxx-large'></span></div><div style='font-size:20px'><span id='relative-source-order' style='font-size:smaller;font-size:larger'></span><span id='relative-important' style='font-size:larger !important;font-size:smaller'></span><span id='relative-sheet-important' style='font-size:larger'></span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        assert!(
            (styles
                .get(node_with_id(&document, "source-order"))
                .font_size
                - 19.2)
                .abs()
                < 0.0001
        );
        assert!(
            (styles.get(node_with_id(&document, "important")).font_size - 128.0 / 9.0).abs()
                < 0.0001
        );
        assert!(
            (styles
                .get(node_with_id(&document, "sheet-important"))
                .font_size
                - 128.0 / 9.0)
                .abs()
                < 0.0001
        );
        assert!(
            (styles
                .get(node_with_id(&document, "inline-important"))
                .font_size
                - 19.2)
                .abs()
                < 0.0001
        );
        assert_eq!(
            styles.get(node_with_id(&document, "unsupported")).font_size,
            24.0
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "relative-source-order"))
                .font_size,
            24.0
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "relative-important"))
                .font_size,
            24.0
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "relative-sheet-important"))
                .font_size,
            16.0
        );
    }

    #[test]
    fn font_size_css_wide_values_follow_inheritance_initial_and_cascade() {
        let document = parse(
            "<style>#sheet-important { font-size: inherit !important; }</style><div id='parent' style='font-size:24px'><span id='inherit' style='font-size:inherit'></span><span id='unset' style='font-size:unset'></span><span id='initial' style='font-size:initial;line-height:150%'></span><span id='initial-after' style='font-size:inherit;font-size:INITIAL'></span><span id='inherit-after' style='font-size:initial;font-size:inherit'></span><span id='inline-important' style='font-size:inherit !important;font-size:initial'></span><span id='sheet-important' style='font-size:initial'></span><span id='unsupported' style='font-size:initial 18px;font-size:revert'></span></div><div id='root-inherit' style='font-size:inherit'></div><div id='root-unset' style='font-size:unset'></div><div id='root-initial' style='font-size:initial'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        for id in [
            "inherit",
            "unset",
            "inherit-after",
            "inline-important",
            "sheet-important",
            "unsupported",
        ] {
            assert_eq!(
                styles.get(node_with_id(&document, id)).font_size,
                24.0,
                "{id}"
            );
        }
        for id in [
            "initial",
            "initial-after",
            "root-inherit",
            "root-unset",
            "root-initial",
        ] {
            assert_eq!(
                styles.get(node_with_id(&document, id)).font_size,
                16.0,
                "{id}"
            );
        }
        assert!(matches!(
            styles.get(node_with_id(&document, "initial")).line_height,
            LineHeight::Length(value) if value == 24.0
        ));
    }

    #[test]
    fn absolute_length_units_resolve_through_existing_length_properties() {
        let document = parse(
            "<div id='lengths' style='font-size:12pt;width:1in;margin-left:0.5in;padding-top:6pc;line-height:1.5cm'></div>",
        )
        .unwrap();
        let style = compute_styles(&document).get(node_with_id(&document, "lengths"));

        assert_eq!(style.font_size, 16.0);
        assert_eq!(style.width, Some(LengthPercentage::Length(96.0)));
        assert_eq!(style.margin_left, 48.0);
        assert_eq!(style.padding_top, 96.0);
        assert!(
            matches!(style.line_height, LineHeight::Length(value) if (value - 96.0 * 1.5 / 2.54).abs() < 0.0001)
        );
    }

    #[test]
    fn viewport_percentage_units_resolve_in_sizing_declarations() {
        let document = parse(
            "<head><link id='viewport-css' rel='stylesheet' href='sizing.css'><style>#sheet { width:25VW;height:50vH;min-width:10vw;max-width:75vw;min-height:25vh;max-height:80vh } #cascade { width:40vw !important }</style></head><div id='linked'></div><div id='sheet'></div><div id='cascade' style='width:50vw !important;width:20vw'></div><div id='invalid' style='width:10vw;width:calc(10vw + 2rem)'></div><div id='negative' style='width:10vw;width:-1vw;min-width:10vmin;min-width:-1vmin'></div><div id='bad-viewport' style='width:10vw;height:10vh;min-width:1vmin;max-height:1vmax'></div>",
        )
        .unwrap();
        let linked_sources = [LinkedStylesheetSource {
            link_node: node_with_id(&document, "viewport-css"),
            source: "#linked { width: 10VMIN; height: 10VMAX; }",
        }];
        let styles = compute_styles_with_linked_stylesheets_for_viewport(
            &document,
            &linked_sources,
            MediaViewport::new(800.0, 600.0),
        )
        .unwrap();
        let linked = styles.get(node_with_id(&document, "linked"));
        let sheet = styles.get(node_with_id(&document, "sheet"));
        let cascade = styles.get(node_with_id(&document, "cascade"));
        let invalid = styles.get(node_with_id(&document, "invalid"));
        let negative = styles.get(node_with_id(&document, "negative"));

        assert_eq!(linked.width, Some(LengthPercentage::Length(60.0)));
        assert_eq!(linked.height, Some(80.0));
        assert_eq!(sheet.width, Some(LengthPercentage::Length(200.0)));
        assert_eq!(sheet.height, Some(300.0));
        assert_eq!(sheet.min_width, LengthPercentage::Length(80.0));
        assert_eq!(sheet.max_width, Some(LengthPercentage::Length(600.0)));
        assert_eq!(sheet.min_height, 150.0);
        assert_eq!(sheet.max_height, Some(480.0));
        assert_eq!(cascade.width, Some(LengthPercentage::Length(400.0)));
        assert_eq!(invalid.width, Some(LengthPercentage::Length(80.0)));
        assert_eq!(negative.width, Some(LengthPercentage::Length(80.0)));
        assert_eq!(negative.min_width, LengthPercentage::Length(60.0));

        let without_viewport = compute_styles(&document);
        assert_eq!(
            without_viewport.get(node_with_id(&document, "sheet")).width,
            None
        );

        let bad_width_viewport = compute_styles_with_linked_stylesheets_for_viewport(
            &document,
            &[],
            MediaViewport::new(f32::NAN, 600.0),
        )
        .unwrap();
        let bad_viewport = bad_width_viewport.get(node_with_id(&document, "bad-viewport"));
        assert_eq!(bad_viewport.width, None);
        assert_eq!(bad_viewport.height, Some(60.0));
        assert_eq!(bad_viewport.min_width, LengthPercentage::Length(0.0));
        assert_eq!(bad_viewport.max_height, None);

        let portrait = compute_styles_with_linked_stylesheets_for_viewport(
            &document,
            &linked_sources,
            MediaViewport::new(500.0, 900.0),
        )
        .unwrap();
        let portrait_linked = portrait.get(node_with_id(&document, "linked"));
        assert_eq!(portrait_linked.width, Some(LengthPercentage::Length(50.0)));
        assert_eq!(portrait_linked.height, Some(90.0));
    }

    #[test]
    fn viewport_calc_lengths_resolve_in_sizing_declarations() {
        let document = parse(
            "<style>#cascade { width:calc(10vw + 5px) !important; }</style><div id='calc' style='width:calc(10vw + 24px);height:calc(20vh - 10px);min-width:calc(1vmin + 2px);max-width:calc(5vmax);min-height:calc(10vh);max-height:calc(10vw + 100px)'></div><div id='cascade' style='width:calc(20vw + 1px);width:calc(5vmax + 1px) !important;width:calc(1vw + 99px)'></div><div id='fallback' style='width:12px;width:calc(10vw + 2px)'></div>",
        )
        .unwrap();
        let style_for = |viewport| {
            compute_styles_with_linked_stylesheets_for_viewport(&document, &[], viewport).unwrap()
        };
        let landscape = style_for(MediaViewport::new(800.0, 600.0));
        let calc = landscape.get(node_with_id(&document, "calc"));
        assert_eq!(calc.width, Some(LengthPercentage::Length(104.0)));
        assert_eq!(calc.height, Some(110.0));
        assert_eq!(calc.min_width, LengthPercentage::Length(8.0));
        assert_eq!(calc.max_width, Some(LengthPercentage::Length(40.0)));
        assert_eq!(calc.min_height, 60.0);
        assert_eq!(calc.max_height, Some(180.0));
        assert_eq!(
            landscape.get(node_with_id(&document, "cascade")).width,
            Some(LengthPercentage::Length(41.0))
        );
        assert_eq!(
            landscape.get(node_with_id(&document, "fallback")).width,
            Some(LengthPercentage::Length(82.0))
        );

        let portrait = style_for(MediaViewport::new(500.0, 900.0));
        let calc = portrait.get(node_with_id(&document, "calc"));
        assert_eq!(calc.width, Some(LengthPercentage::Length(74.0)));
        assert_eq!(calc.height, Some(170.0));
        assert_eq!(calc.min_width, LengthPercentage::Length(7.0));
        assert_eq!(calc.max_width, Some(LengthPercentage::Length(45.0)));
        assert_eq!(calc.min_height, 90.0);
        assert_eq!(calc.max_height, Some(150.0));

        let without_viewport = compute_styles(&document);
        assert_eq!(
            without_viewport.get(node_with_id(&document, "calc")).width,
            None
        );
        assert_eq!(
            without_viewport
                .get(node_with_id(&document, "fallback"))
                .width,
            Some(LengthPercentage::Length(12.0))
        );

        let invalid_width_viewport = style_for(MediaViewport::new(f32::NAN, 600.0));
        let calc = invalid_width_viewport.get(node_with_id(&document, "calc"));
        assert_eq!(calc.width, None);
        assert_eq!(calc.height, Some(110.0));
        assert_eq!(calc.min_width, LengthPercentage::Length(0.0));
        assert_eq!(calc.max_width, None);
        assert_eq!(calc.min_height, 60.0);
        assert_eq!(calc.max_height, None);
    }

    #[test]
    fn absolute_length_calc_sums_resolve_and_preserve_cascade_rules() {
        let document = parse(
            "<style>#important { width: calc(1pc + 24px) !important; }</style><div id='valid' style='width:calc(1in + 24px);margin-left:calc(1px - 4px);padding-top:calc(1pt + 1px);font-size:calc(12pt + 4px);line-height:calc(12px + 4px);position:relative;left:calc(1pc + 12px);border-left-width:calc(1pt + 1px);outline-width:calc(1px + 1px);outline-offset:calc(1px - 2px);tab-size:calc(1pc + 8px);text-indent:calc(1pc - 4px);word-spacing:calc(1px + 2px);letter-spacing:calc(1px + 3px);row-gap:calc(1pc + 8px);column-gap:calc(1pt + 2px);flex-basis:calc(1in - 56px)'></div><div id='invalid' style='width:calc(1in + 24px);width:calc(1em + 2px)'></div><div id='important' style='width:calc(1in + 24px)'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let valid = styles.get(node_with_id(&document, "valid"));
        let invalid = styles.get(node_with_id(&document, "invalid"));
        let important = styles.get(node_with_id(&document, "important"));

        assert_eq!(valid.width, Some(LengthPercentage::Length(120.0)));
        assert_eq!(valid.margin_left, -3.0);
        assert!((valid.padding_top - (96.0 / 72.0 + 1.0)).abs() < 0.0001);
        assert_eq!(valid.font_size, 20.0);
        assert!(matches!(valid.line_height, LineHeight::Length(value) if value == 16.0));
        assert_eq!(valid.position, Position::Relative);
        assert_eq!(valid.relative_offset_x, 28.0);
        assert!((valid.border.widths[3] - (96.0 / 72.0 + 1.0)).abs() < 0.0001);
        assert_eq!(valid.outline.width, 2.0);
        assert_eq!(valid.outline.offset, -1.0);
        assert!(valid.tab_size.is_length());
        assert_eq!(valid.tab_size.value(), 24.0);
        assert_eq!(valid.text_indent, LengthPercentage::Length(12.0));
        assert_eq!(valid.word_spacing, 3.0);
        assert_eq!(valid.letter_spacing, 4.0);
        assert_eq!(valid.row_gap, LengthPercentage::Length(24.0));
        assert!(matches!(
            valid.column_gap,
            LengthPercentage::Length(value) if (value - (96.0 / 72.0 + 2.0)).abs() < 0.0001
        ));
        assert_eq!(valid.flex_basis, FlexBasis::Length(40.0));
        assert_eq!(invalid.width, Some(LengthPercentage::Length(120.0)));
        assert_eq!(important.width, Some(LengthPercentage::Length(40.0)));
    }

    #[test]
    fn relative_font_weight_keywords_follow_the_parent_mapping() {
        let mappings = [
            (100, 400, 100),
            (200, 400, 100),
            (300, 400, 100),
            (400, 700, 100),
            (500, 700, 100),
            (600, 900, 400),
            (700, 900, 400),
            (800, 900, 700),
            (900, 900, 700),
        ];
        let mut markup = String::from("<main>");
        for (parent, _, _) in mappings {
            markup.push_str(&format!(
                "<div style='font-weight:{parent}'><span id='bolder-{parent}' style='font-weight:bolder'></span><span id='lighter-{parent}' style='font-weight:lighter'></span></div>"
            ));
        }
        markup.push_str(
            "<div style='font-weight:500'><span id='nested-parent' style='font-weight:bolder'><i id='nested-child' style='font-weight:bolder'></i></span></div>",
        );
        markup.push_str("</main>");
        let document = parse(&markup).unwrap();
        let styles = compute_styles(&document);

        for (parent, expected_bolder, expected_lighter) in mappings {
            let bolder_id = format!("bolder-{parent}");
            let lighter_id = format!("lighter-{parent}");
            assert_eq!(
                styles.get(node_with_id(&document, &bolder_id)).font_weight,
                expected_bolder,
                "bolder from {parent}"
            );
            assert_eq!(
                styles.get(node_with_id(&document, &lighter_id)).font_weight,
                expected_lighter,
                "lighter from {parent}"
            );
        }
        assert_eq!(
            styles
                .get(node_with_id(&document, "nested-parent"))
                .font_weight,
            700
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "nested-child"))
                .font_weight,
            900
        );
    }

    #[test]
    fn relative_font_weight_keywords_follow_cascade_order_and_importance() {
        let document = parse(
            "<style>#sheet-important { font-weight:bolder !important; } #inline-important { font-weight:bolder !important; }</style><div style='font-weight:500'><span id='source-order' style='font-weight:bolder;font-weight:lighter'></span><span id='important' style='font-weight:bolder !important;font-weight:lighter'></span><span id='sheet-important' style='font-weight:100'></span><span id='inline-important' style='font-weight:lighter !important'></span><span id='invalid' style='font-weight:bolder;font-weight:invalid'></span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        for (id, expected) in [
            ("source-order", 100),
            ("important", 700),
            ("sheet-important", 700),
            ("inline-important", 100),
            ("invalid", 700),
        ] {
            assert_eq!(
                styles.get(node_with_id(&document, id)).font_weight,
                expected,
                "{id}"
            );
        }
    }

    #[test]
    fn font_weight_inherit_copies_parent_computed_value_and_root_initial() {
        let document = parse(
            "<html id='root' style='font-weight:inherit'><head><style>#sheet-important { font-weight:100 !important } #inline-important { font-weight:100 !important }</style></head><body><div style='font-weight:600'><span id='source-order' style='font-weight:200;font-weight:inherit'></span><span id='important' style='font-weight:inherit !important;font-weight:100'></span><span id='sheet-important' style='font-weight:inherit'></span><span id='inline-important' style='font-weight:inherit !important'></span><span id='invalid' style='font-weight:inherit;font-weight:inherit bold'></span></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        assert_eq!(styles.get(node_with_id(&document, "root")).font_weight, 400);
        for (id, expected) in [
            ("source-order", 600),
            ("important", 600),
            ("sheet-important", 100),
            ("inline-important", 600),
            ("invalid", 600),
        ] {
            assert_eq!(
                styles.get(node_with_id(&document, id)).font_weight,
                expected,
                "{id}"
            );
        }
    }

    #[test]
    fn font_weight_css_wide_initial_and_unset_follow_cascade_and_root_defaulting() {
        let document = parse(
            "<html id='root' style='font-weight:unset'><head><style>#sheet-important { font-weight:100 !important } #inline-important { font-weight:initial !important }</style></head><body><div style='font-weight:600'><span id='initial' style='font-weight:900;font-weight:initial'></span><span id='unset' style='font-weight:100;font-weight:unset'></span><span id='important' style='font-weight:initial !important;font-weight:700'></span><span id='sheet-important' style='font-weight:unset'></span><span id='inline-important' style='font-weight:600;font-weight:unset !important'></span><span id='invalid' style='font-weight:initial;font-weight:unset bold'></span></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        assert_eq!(styles.get(node_with_id(&document, "root")).font_weight, 400);
        for (id, expected) in [
            ("initial", 400),
            ("unset", 600),
            ("important", 400),
            ("sheet-important", 100),
            ("inline-important", 600),
            ("invalid", 400),
        ] {
            assert_eq!(
                styles.get(node_with_id(&document, id)).font_weight,
                expected,
                "{id}"
            );
        }
    }

    #[test]
    fn font_style_css_wide_values_follow_inheritance_source_order_and_importance() {
        let document = parse(
            "<html id='root' style='font-style:inherit'><head><style>#sheet-important { font-style:italic !important } #inline-important { font-style:initial !important }</style></head><body><div style='font-style:italic'><span id='default'></span><span id='initial' style='font-style:inherit;font-style:initial'></span><span id='inherit' style='font-style:normal;font-style:inherit'></span><span id='unset' style='font-style:normal;font-style:unset'></span><span id='important' style='font-style:initial !important;font-style:italic'></span><span id='sheet-important' style='font-style:initial'></span><span id='inline-important' style='font-style:italic !important'></span><span id='invalid' style='font-style:initial;font-style:inherit italic'></span></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        assert!(!styles.get(node_with_id(&document, "root")).italic);
        for (id, expected) in [
            ("default", true),
            ("initial", false),
            ("inherit", true),
            ("unset", true),
            ("important", false),
            ("sheet-important", true),
            ("inline-important", true),
            ("invalid", false),
        ] {
            assert_eq!(
                styles.get(node_with_id(&document, id)).italic,
                expected,
                "{id}"
            );
        }
    }

    #[test]
    fn inline_style_declarations_override_rules_and_ignore_invalid_values() {
        let document = parse(
            "<style>#target { color: red; width: 40px; }</style><p id='target' style='color: #123456; width: 10; background-color: #abcdef; padding: 2px;'>text</p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let target = document
            .node_ids()
            .find(|&id| {
                matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "target"))
            })
            .unwrap();
        let style = styles.get(target);

        assert_eq!(style.color, super::Color::rgb(18, 52, 86));
        assert_eq!(style.width, Some(LengthPercentage::Length(40.0)));
        assert!(!style.width_auto);
        assert_eq!(style.background, super::Color::rgb(171, 205, 239));
        assert_eq!(style.padding_top, 2.0);
    }

    #[test]
    fn important_declarations_follow_priority_inline_specificity_and_order() {
        let document = parse(
            "<style>#priority { color: blue !important; color: teal !IMPORTANT; width: 30px !important; background-color: red !important; padding: 2px !important; padding-left: 4px !important; font-size: 25px; } div { color: purple !important; font-size: 17px !important; } #normal { color: red !important; }</style><div id='priority' style='color: orange; width: 10px; background-color: green ! important; padding: 8px'></div><p id='normal' style='color: blue'></p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let priority = styles.get(node_with_id(&document, "priority"));
        let normal = styles.get(node_with_id(&document, "normal"));

        assert_eq!(priority.color, Color::rgb(0, 128, 128));
        assert_eq!(priority.width, Some(LengthPercentage::Length(30.0)));
        assert_eq!(priority.background, Color::rgb(0, 128, 0));
        assert_eq!(priority.padding_top, 2.0);
        assert_eq!(priority.padding_right, 2.0);
        assert_eq!(priority.padding_bottom, 2.0);
        assert_eq!(priority.padding_left, 4.0);
        assert_eq!(priority.font_size, 17.0);
        assert_eq!(normal.color, Color::rgb(255, 0, 0));
    }

    #[test]
    fn placeholder_text_transform_overrides_inherited_host_value() {
        let document = parse(
            "<style>#caps::placeholder { text-transform: uppercase !important; } #reset::placeholder { text-transform: none; }</style><input id='inherited' placeholder='hint' style='text-transform:full-width'><input id='caps' placeholder='hint' style='text-transform:lowercase'><input id='reset' placeholder='hint' style='text-transform:uppercase'>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let node = |id| node_with_id(&document, id);

        assert_eq!(
            styles.text_transform_components(node("inherited")),
            TextTransformComponents::new(TextTransformCase::None, true, false)
        );
        assert_eq!(
            styles.placeholder_text_transform_components(node("inherited")),
            None,
            "the pseudo-element inherits its host's value"
        );
        assert_eq!(
            styles.placeholder_text_transform_components(node("caps")),
            Some(TextTransformComponents::new(
                TextTransformCase::Uppercase,
                false,
                false,
            ))
        );
        assert_eq!(
            styles.placeholder_text_transform_components(node("reset")),
            Some(TextTransformComponents::default()),
            "an explicit pseudo-element 'none' overrides an inherited host transform"
        );

        let memory = styles.memory_stats();
        assert_eq!(memory.placeholder_text_transform_count, 2);
        assert!(
            memory.placeholder_text_transform_buffer_capacity_bytes
                >= 2 * std::mem::size_of::<(NodeId, TextTransformComponents)>()
        );
        assert!(
            memory.accounted_bytes() >= memory.placeholder_text_transform_buffer_capacity_bytes
        );
    }

    #[test]
    fn computed_value_equality_includes_composed_text_transform_overrides() {
        let plain = parse("<input value='A' style='text-transform:uppercase'>").unwrap();
        let composed =
            parse("<input value='A' style='text-transform:uppercase full-width'>").unwrap();
        let plain_styles = compute_styles(&plain);
        let composed_styles = compute_styles(&composed);
        let plain_input = plain
            .node_ids()
            .find(|&node| matches!(plain.node(node).map(|node| node.kind()), Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("input")))
            .unwrap();
        let composed_input = composed
            .node_ids()
            .find(|&node| matches!(composed.node(node).map(|node| node.kind()), Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("input")))
            .unwrap();

        assert_eq!(
            plain_styles.get(plain_input).text_transform,
            composed_styles.get(composed_input).text_transform,
            "the compatibility projection cannot represent the width operation"
        );
        assert_ne!(
            plain_styles.text_transform_components(plain_input),
            composed_styles.text_transform_components(composed_input)
        );
        assert!(!plain_styles.has_same_computed_values(&composed_styles));
    }

    #[test]
    fn placeholder_color_and_decoration_cascade_without_leaking_other_properties_to_input() {
        let document = parse(
            "<style>.field::placeholder { color:green; text-decoration-line:underline !important; text-decoration-style:double !important; } input::placeholder { color:red; } #target::placeholder { color:teal; text-decoration-line:overline; text-decoration-style:solid !important; } #target::placeholder { color:orange; } #target::placeholder { color:purple !important; } .field::placeholder { color:blue !important; } #target::placeholder { color:#abcdef !important; text-decoration-color:currentColor !important; background-color:#fedcba; font-size:80px; } #color-only::placeholder { color:#abcdef; } #shorthand::placeholder { text-decoration: double #0055cc underline; }</style><input id='target' class='field' placeholder='hint' style='color:#112233;background-color:#445566'> <input id='color-only' placeholder='hint' style='text-decoration-line:underline'> <input id='shorthand' placeholder='hint'> <input id='unsupported' type='checkbox' placeholder='hint'> <input id='missing' style='color:#778899'>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let target = node_with_id(&document, "target");
        let color_only = node_with_id(&document, "color-only");
        let shorthand = node_with_id(&document, "shorthand");
        let unsupported = node_with_id(&document, "unsupported");
        let missing = node_with_id(&document, "missing");
        let target_style = styles.get(target);

        assert_eq!(target_style.color, Color::rgb(0x11, 0x22, 0x33));
        assert_eq!(target_style.background, Color::rgb(0x44, 0x55, 0x66));
        assert_eq!(target_style.font_size, ComputedStyle::default().font_size);
        assert_eq!(
            styles.placeholder_color(target),
            Some(Color::rgb(0xab, 0xcd, 0xef))
        );
        assert_eq!(
            styles.placeholder_color(color_only),
            Some(Color::rgb(0xab, 0xcd, 0xef))
        );
        assert_eq!(
            styles.placeholder_text_decoration(target),
            Some((
                TextDecorationLine::Underline,
                TextDecorationStyle::Solid,
                Color::rgb(0xab, 0xcd, 0xef),
            ))
        );
        assert_eq!(
            styles.placeholder_text_decoration(shorthand),
            Some((
                TextDecorationLine::Underline,
                TextDecorationStyle::Double,
                Color::rgb(0x00, 0x55, 0xcc),
            ))
        );
        assert_eq!(styles.placeholder_color(unsupported), None);
        assert_eq!(styles.placeholder_color(missing), None);
        assert_eq!(
            styles.placeholder_color(shorthand),
            Some(Color::rgb(255, 0, 0))
        );
        assert_eq!(styles.placeholder_text_decoration(color_only), None);
        assert_eq!(styles.placeholder_text_decoration(unsupported), None);
        assert_eq!(styles.placeholder_text_decoration(missing), None);

        let memory = styles.memory_stats();
        assert_eq!(memory.placeholder_color_count, 3);
        assert_eq!(memory.placeholder_decoration_count, 2);
        assert!(
            memory.placeholder_color_buffer_capacity_bytes
                >= memory.placeholder_color_count * std::mem::size_of::<(NodeId, Color)>()
        );
        assert!(
            memory.placeholder_decoration_buffer_capacity_bytes
                >= memory.placeholder_decoration_count
                    * std::mem::size_of::<(NodeId, TextDecorationLine, TextDecorationStyle, Color,)>(
                    )
        );
        let baseline = parse(
            "<style>input { color:#112233; background-color:#445566; }</style><input id='target' class='field' placeholder='hint' style='color:#112233;background-color:#445566'> <input id='unsupported' type='checkbox' placeholder='hint'> <input id='missing' style='color:#778899'>",
        )
        .unwrap();
        assert!(!styles.has_same_computed_values(&compute_styles(&baseline)));
    }

    #[test]
    fn css_color_4_hex_alpha_reaches_computed_text_background_and_border_colors() {
        let document = parse(
            "<style>#target { color: #f008; background-color: #12345680; border-color: #abcd; border-style: solid; border-width: 1px; }</style><p id='target'>text</p>",
        )
        .unwrap();
        let style = compute_styles(&document).get(node_with_id(&document, "target"));

        assert_eq!(style.color, Color::rgba(255, 0, 0, 136));
        assert_eq!(style.background, Color::rgba(0x12, 0x34, 0x56, 0x80));
        assert_eq!(
            style.border.colors,
            [Color::rgba(0xaa, 0xbb, 0xcc, 0xdd); 4]
        );
        assert_eq!(style.border.styles, [BorderStyle::Solid; 4]);
    }

    #[test]
    fn css_ui_outline_shorthand_cascades_current_color_without_inheriting() {
        let document = parse(
            "<style>#target { color:#123456; outline: 2px solid currentColor; outline-offset:4px } #reset { color:red; outline:5px solid blue; outline-offset:-3px; outline:none }</style><div id='target'><span id='child'>text</span></div><div id='reset'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let target = styles.get(node_with_id(&document, "target"));
        let child = styles.get(node_with_id(&document, "child"));
        let reset = styles.get(node_with_id(&document, "reset"));

        assert_eq!(target.outline.width, 2.0);
        assert_eq!(target.outline.offset, 4.0);
        assert_eq!(target.outline.style, OutlineStyle::Solid);
        assert_eq!(target.outline.color, Color::rgb(18, 52, 86));
        assert!(target.outline.is_painted());
        assert_eq!(child.outline.style, OutlineStyle::None);
        assert_eq!(child.outline.offset, 0.0);
        assert_eq!(reset.outline.width, 3.0);
        assert_eq!(reset.outline.offset, -3.0);
        assert_eq!(reset.outline.style, OutlineStyle::None);
        assert_eq!(reset.outline.color, Color::rgb(255, 0, 0));
        assert_eq!(ComputedStyle::default().outline.offset, 0.0);
    }

    #[test]
    fn relative_outline_lengths_use_final_font_bases_and_fallback_atomically() {
        let document = parse(
            "<style>#important { outline-width:2em !important }</style><html id='root' style='font-size:20px;outline-width:calc(.5rem + 1px)'><body><div id='before' style='outline-width:calc(1em + 2px);outline-offset:calc(1rem - 25px);font-size:10px'></div><div id='after' style='font-size:30px;outline:calc(.5em + 2rem) solid red;outline-offset:calc(1px - .5em)'></div><div id='standalone' style='font-size:10px;outline:1em solid #123456;outline-offset:-1rem'></div><div id='negative' style='font-size:10px;outline:5px solid blue;outline-width:calc(1em - 100px);outline-offset:4px;outline:calc(1em - 100px) none red'></div><div id='overflow' style='font-size:3000px;outline:6px solid blue;outline:2em none red;outline-offset:5px;outline-offset:2em'></div><div id='important' style='font-size:10px;outline-width:1em'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let outline_for = |id| styles.get(node_with_id(&document, id)).outline;

        assert_eq!(outline_for("root").width, 11.0);
        let before = outline_for("before");
        assert_eq!(before.width, 12.0);
        assert_eq!(before.offset, -5.0);

        let after = outline_for("after");
        assert_eq!(after.width, 55.0);
        assert_eq!(after.offset, -14.0);
        assert_eq!(after.style, OutlineStyle::Solid);
        assert_eq!(after.color, Color::rgb(255, 0, 0));

        let standalone = outline_for("standalone");
        assert_eq!(standalone.width, 10.0);
        assert_eq!(standalone.offset, -20.0);
        assert_eq!(standalone.color, Color::rgb(18, 52, 86));

        let negative = outline_for("negative");
        assert_eq!(negative.width, 5.0);
        assert_eq!(negative.offset, 4.0);
        assert_eq!(negative.style, OutlineStyle::Solid);
        assert_eq!(negative.color, Color::rgb(0, 0, 255));

        let overflow = outline_for("overflow");
        assert_eq!(overflow.width, 6.0);
        assert_eq!(overflow.offset, 5.0);
        assert_eq!(overflow.style, OutlineStyle::Solid);
        assert_eq!(overflow.color, Color::rgb(0, 0, 255));
        assert_eq!(outline_for("important").width, 20.0);
    }

    #[test]
    fn css_ui_outline_style_initial_and_unset_reset_only_the_style() {
        let document = parse(
            "<style>#important-reset { outline-style: solid !important }</style><div id='initial' style='outline: 7px solid red; outline-offset: 4px; outline-style: initial'></div><div id='unset' style='outline: 8px solid blue; outline-offset: -3px; outline-style: unset'></div><div id='order-reset' style='outline-style: solid; outline-style: initial'></div><div id='order-solid' style='outline-style: initial; outline-style: solid'></div><div id='important-reset' style='outline-style: none'></div><div id='important-solid' style='outline-style: initial !important; outline-style: solid'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |id| styles.get(node_with_id(&document, id));

        let initial = style_for("initial").outline;
        assert_eq!(initial.style, OutlineStyle::None);
        assert_eq!(initial.width, 7.0);
        assert_eq!(initial.offset, 4.0);
        assert_eq!(initial.color, Color::rgb(255, 0, 0));

        let unset = style_for("unset").outline;
        assert_eq!(unset.style, OutlineStyle::None);
        assert_eq!(unset.width, 8.0);
        assert_eq!(unset.offset, -3.0);
        assert_eq!(unset.color, Color::rgb(0, 0, 255));

        assert_eq!(style_for("order-reset").outline.style, OutlineStyle::None);
        assert_eq!(style_for("order-solid").outline.style, OutlineStyle::Solid);
        assert_eq!(
            style_for("important-reset").outline.style,
            OutlineStyle::Solid
        );
        assert_eq!(
            style_for("important-solid").outline.style,
            OutlineStyle::None
        );
    }

    #[test]
    fn css_ui_outline_remaining_initial_and_unset_values_reset_only_their_fields() {
        let document = parse(
            "<style>#important-reset { outline-width: 6px !important } #important-initial { outline-width: initial !important }</style><div id='initial' style='color:#123456;outline:8px solid blue;outline-offset:4px;outline-color:initial;outline-width:initial'></div><div id='unset' style='color:#654321;outline:8px solid red;outline-offset:4px;outline-color:unset;outline-width:unset;outline-offset:unset'></div><div id='offset-initial' style='outline:6px solid blue;outline-offset:4px;outline-offset:initial'></div><div id='shorthand-initial' style='color:#123456;outline:8px solid red;outline-offset:5px;outline:initial'></div><div id='shorthand-unset' style='color:#654321;outline:8px solid blue;outline-offset:-3px;outline:unset'></div><div id='order-reset' style='outline-width:5px;outline-width:initial'></div><div id='order-explicit' style='outline-width:initial;outline-width:5px'></div><div id='important-reset' style='outline-width:initial'></div><div id='important-initial' style='outline-width:6px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |id| styles.get(node_with_id(&document, id)).outline;

        let initial = style_for("initial");
        assert_eq!(initial.color, Color::rgb(18, 52, 86));
        assert_eq!(initial.width, 3.0);
        assert_eq!(initial.offset, 4.0);
        assert_eq!(initial.style, OutlineStyle::Solid);

        let unset = style_for("unset");
        assert_eq!(unset.color, Color::rgb(101, 67, 33));
        assert_eq!(unset.width, 3.0);
        assert_eq!(unset.offset, 0.0);
        assert_eq!(unset.style, OutlineStyle::Solid);

        let offset_initial = style_for("offset-initial");
        assert_eq!(offset_initial.color, Color::rgb(0, 0, 255));
        assert_eq!(offset_initial.width, 6.0);
        assert_eq!(offset_initial.offset, 0.0);
        assert_eq!(offset_initial.style, OutlineStyle::Solid);

        for (id, color, offset) in [
            ("shorthand-initial", Color::rgb(18, 52, 86), 5.0),
            ("shorthand-unset", Color::rgb(101, 67, 33), -3.0),
        ] {
            let shorthand = style_for(id);
            assert_eq!(shorthand.color, color);
            assert_eq!(shorthand.width, 3.0);
            assert_eq!(shorthand.style, OutlineStyle::None);
            assert_eq!(shorthand.offset, offset);
        }

        assert_eq!(style_for("order-reset").width, 3.0);
        assert_eq!(style_for("order-explicit").width, 5.0);
        assert_eq!(style_for("important-reset").width, 6.0);
        assert_eq!(style_for("important-initial").width, 3.0);
    }

    #[test]
    fn css_ui_outline_inherit_copies_parent_fields_and_follows_cascade() {
        let red = Color::rgb(255, 0, 0);
        let green = Color::rgb(0, 128, 0);
        let blue = Color::rgb(0, 0, 255);
        let root_color = Color::rgb(16, 32, 48);
        let document = parse(
            "<html id='root' style='color:#102030;outline:inherit;outline-offset:inherit'><body><div id='parent' style='outline:8px solid red;outline-offset:-3px'><span id='all' style='outline-offset:5px;outline:inherit'></span><span id='color' style='outline:2px solid green;outline-color:inherit'></span><span id='style' style='outline:2px none green;outline-style:inherit'></span><span id='width' style='outline:2px solid green;outline-width:inherit'></span><span id='offset' style='outline:2px solid green;outline-offset:inherit'></span><span id='before' style='outline:inherit;outline:1px solid blue'></span><span id='after' style='outline:1px solid blue;outline:inherit'></span><span id='important-before' style='outline:1px solid blue !important;outline:inherit'></span><span id='important-after' style='outline:1px solid blue;outline:inherit !important'></span><span id='longhand-important-before' style='outline-width:1px !important;outline-width:inherit'></span><span id='longhand-important-after' style='outline-width:1px;outline-width:inherit !important'></span><span id='default'></span></div><div id='current-parent' style='color:red;outline:8px solid currentColor'><span id='current-all' style='color:blue;outline:inherit'></span><span id='current-color' style='color:green;outline:2px solid red;outline-color:inherit'></span></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let outline_for = |target: &str| styles.get(node_with_id(&document, target)).outline;

        let root = outline_for("root");
        assert_eq!(root.width, 3.0);
        assert_eq!(root.style, OutlineStyle::None);
        assert_eq!(root.color, root_color);
        assert_eq!(root.offset, 0.0);

        let parent = outline_for("parent");
        assert_eq!(parent.width, 8.0);
        assert_eq!(parent.style, OutlineStyle::Solid);
        assert_eq!(parent.color, red);
        assert_eq!(parent.offset, -3.0);

        let all = outline_for("all");
        assert_eq!(all.width, parent.width);
        assert_eq!(all.style, parent.style);
        assert_eq!(all.color, parent.color);
        assert_eq!(all.offset, 5.0);

        let color = outline_for("color");
        assert_eq!(color.width, 2.0);
        assert_eq!(color.style, OutlineStyle::Solid);
        assert_eq!(color.color, red);
        assert_eq!(color.offset, 0.0);

        let style = outline_for("style");
        assert_eq!(style.width, 2.0);
        assert_eq!(style.style, OutlineStyle::Solid);
        assert_eq!(style.color, green);
        assert_eq!(style.offset, 0.0);

        let width = outline_for("width");
        assert_eq!(width.width, 8.0);
        assert_eq!(width.style, OutlineStyle::Solid);
        assert_eq!(width.color, green);
        assert_eq!(width.offset, 0.0);

        let offset = outline_for("offset");
        assert_eq!(offset.width, 2.0);
        assert_eq!(offset.style, OutlineStyle::Solid);
        assert_eq!(offset.color, green);
        assert_eq!(offset.offset, -3.0);

        for (target, expected_width, expected_color) in [
            ("before", 1.0, blue),
            ("after", 8.0, red),
            ("important-before", 1.0, blue),
            ("important-after", 8.0, red),
        ] {
            let outline = outline_for(target);
            assert_eq!(outline.width, expected_width, "{target}");
            assert_eq!(outline.color, expected_color, "{target}");
            assert_eq!(outline.style, OutlineStyle::Solid, "{target}");
            assert_eq!(outline.offset, 0.0, "{target}");
        }
        assert_eq!(outline_for("longhand-important-before").width, 1.0);
        assert_eq!(outline_for("longhand-important-after").width, 8.0);

        let default = outline_for("default");
        assert_eq!(default.width, 3.0);
        assert_eq!(default.style, OutlineStyle::None);
        assert_eq!(default.offset, 0.0);

        assert_eq!(outline_for("current-parent").color, red);
        let current_all = outline_for("current-all");
        assert_eq!(current_all.width, 8.0);
        assert_eq!(current_all.style, OutlineStyle::Solid);
        assert_eq!(current_all.color, blue);
        let current_color = outline_for("current-color");
        assert_eq!(current_color.width, 2.0);
        assert_eq!(current_color.style, OutlineStyle::Solid);
        assert_eq!(current_color.color, green);
    }

    #[test]
    fn css_ui_caret_color_inherits_current_color_and_resolves_it_at_use() {
        let document = parse(
            "<style>#auto { color:red } #specified { color:red; caret-color:blue } #current { caret-color:currentColor; color:#123456 } #focused:focus { caret-color:green }</style><div id='auto'><span id='auto-child' style='color:blue'></span></div><div id='specified'><span id='specified-child' style='color:red'></span></div><div id='current'><span id='current-child' style='color:green'></span></div><input id='focused' style='color:red'>",
        )
        .unwrap();
        let focused = node_with_id(&document, "focused");
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(focused),
                ..StyleInteractionState::default()
            },
        );
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        let auto_child = style_for("auto-child");
        assert_eq!(auto_child.caret_color, CaretColor::Auto);
        assert_eq!(
            auto_child.caret_color.used_color(auto_child.color),
            Color::rgb(0, 0, 255)
        );

        let specified_child = style_for("specified-child");
        assert_eq!(
            specified_child.caret_color,
            CaretColor::Specified(Color::rgb(0, 0, 255))
        );

        let current_child = style_for("current-child");
        assert_eq!(style_for("current").caret_color, CaretColor::CurrentColor);
        assert_eq!(current_child.caret_color, CaretColor::CurrentColor);
        assert_eq!(
            current_child.caret_color.used_color(current_child.color),
            Color::rgb(0, 128, 0)
        );
        assert_eq!(
            style_for("focused").caret_color,
            CaretColor::Specified(Color::rgb(0, 128, 0))
        );
        assert_eq!(ComputedStyle::default().caret_color, CaretColor::Auto);
    }

    #[test]
    fn borders_are_non_inherited_and_current_color_resolves_after_cascade() {
        let document = parse(
            "<div id='current' style='border-style:solid; border-width:1px 2px 3px 4px; color:#123456'><span id='child'>text</span></div><div id='explicit' style='border-color:blue; color:red; border-style:solid'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        let current = style_for("current");
        assert_eq!(current.border.styles, [BorderStyle::Solid; 4]);
        assert_eq!(current.border.widths, [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(current.border.colors, [Color::rgb(18, 52, 86); 4]);

        let child = style_for("child");
        assert_eq!(child.border.styles, [BorderStyle::None; 4]);
        assert_eq!(child.border.used_widths(), [0.0; 4]);

        let explicit = style_for("explicit");
        assert_eq!(explicit.color, Color::rgb(255, 0, 0));
        assert_eq!(explicit.border.colors, [Color::rgb(0, 0, 255); 4]);
    }

    #[test]
    fn background_clip_cascades_without_inheritance_and_defaults_to_border_box() {
        let document = parse(
            "<div id='parent' style='background-clip:content-box'><span id='child'></span><span id='explicit' style='background-clip:padding-box'></span><span id='invalid' style='background-clip:padding-box;background-clip:text'></span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target| styles.get(node_with_id(&document, target)).background_clip;

        assert_eq!(style_for("parent"), BackgroundClip::ContentBox);
        assert_eq!(style_for("child"), BackgroundClip::BorderBox);
        assert_eq!(style_for("explicit"), BackgroundClip::PaddingBox);
        assert_eq!(style_for("invalid"), BackgroundClip::PaddingBox);
        assert_eq!(
            ComputedStyle::default().background_clip,
            BackgroundClip::BorderBox
        );
        assert_eq!(
            BackgroundClip::ContentBox.insets([f32::MAX; 4], [f32::MAX; 4]),
            [f32::MAX; 4]
        );
    }

    #[test]
    fn background_clip_initial_and_unset_reset_to_border_box_without_changing_color() {
        let document = parse(
            "<div id='parent' style='background-color:#123456;background-clip:content-box'><span id='initial' style='background-color:red;background-clip:content-box;background-clip:INITIAL'></span><span id='unset' style='background-color:blue;background-clip:content-box;background-clip:UnSeT'></span><span id='before' style='background-clip:initial;background-clip:content-box'></span><span id='after' style='background-clip:content-box;background-clip:unset'></span><span id='important' style='background-clip:content-box!important;background-clip:unset'></span><span id='important-reset' style='background-clip:content-box;background-clip:initial!important'></span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        assert_eq!(
            style_for("parent").background_clip,
            BackgroundClip::ContentBox
        );
        assert_eq!(style_for("initial").background, Color::rgb(255, 0, 0));
        assert_eq!(
            style_for("initial").background_clip,
            BackgroundClip::BorderBox
        );
        assert_eq!(style_for("unset").background, Color::rgb(0, 0, 255));
        assert_eq!(
            style_for("unset").background_clip,
            BackgroundClip::BorderBox
        );
        assert_eq!(
            style_for("before").background_clip,
            BackgroundClip::ContentBox
        );
        assert_eq!(
            style_for("after").background_clip,
            BackgroundClip::BorderBox
        );
        assert_eq!(
            style_for("important").background_clip,
            BackgroundClip::ContentBox
        );
        assert_eq!(
            style_for("important-reset").background_clip,
            BackgroundClip::BorderBox
        );
    }

    #[test]
    fn background_clip_inherit_uses_parent_computed_clip_only_when_explicit() {
        let document = parse(
            "<div id='parent' style='background:#123456;background-clip:padding-box'><span id='sibling'></span><span id='inherited' style='background-color:red;background-clip:inherit'></span><div id='nested' style='background-color:green;background-clip:content-box'><span id='nested-inherited' style='background-clip:InHeRiT'></span><span id='before' style='background-clip:inherit;background-clip:border-box'></span><span id='after' style='background-clip:border-box;background-clip:inherit'></span><span id='important' style='background-clip:inherit!important;background-clip:padding-box'></span><span id='important-reset' style='background-clip:inherit;background-clip:padding-box!important'></span></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        assert_eq!(
            style_for("parent").background_clip,
            BackgroundClip::PaddingBox
        );
        assert_eq!(
            style_for("sibling").background_clip,
            BackgroundClip::BorderBox
        );
        assert_eq!(style_for("sibling").background, Color::TRANSPARENT);
        assert_eq!(
            style_for("inherited").background_clip,
            BackgroundClip::PaddingBox
        );
        assert_eq!(style_for("inherited").background, Color::rgb(255, 0, 0));
        assert_eq!(
            style_for("nested").background_clip,
            BackgroundClip::ContentBox
        );
        assert_eq!(
            style_for("nested-inherited").background_clip,
            BackgroundClip::ContentBox
        );
        assert_eq!(
            style_for("before").background_clip,
            BackgroundClip::BorderBox
        );
        assert_eq!(
            style_for("after").background_clip,
            BackgroundClip::ContentBox
        );
        assert_eq!(
            style_for("important").background_clip,
            BackgroundClip::ContentBox
        );
        assert_eq!(
            style_for("important-reset").background_clip,
            BackgroundClip::PaddingBox
        );
    }

    #[test]
    fn background_shorthand_resets_clip_and_obeys_declaration_order() {
        let document = parse(
            "<div id='parent' style='background:#123456;background-clip:content-box'><span id='child'></span><span id='reset' style='background-clip:content-box;background:blue'></span><span id='later' style='background:blue;background-clip:content-box'></span><span id='clear' style='background-color:red;background-clip:content-box;background:none'></span><span id='important' style='background:red!important;background:blue'></span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        let parent = style_for("parent");
        assert_eq!(parent.background, Color::rgb(0x12, 0x34, 0x56));
        assert_eq!(parent.background_clip, BackgroundClip::ContentBox);
        assert_eq!(style_for("child").background, Color::TRANSPARENT);
        assert_eq!(
            style_for("child").background_clip,
            BackgroundClip::BorderBox
        );
        assert_eq!(style_for("reset").background, Color::rgb(0, 0, 255));
        assert_eq!(
            style_for("reset").background_clip,
            BackgroundClip::BorderBox
        );
        assert_eq!(
            style_for("later").background_clip,
            BackgroundClip::ContentBox
        );
        assert_eq!(style_for("clear").background, Color::TRANSPARENT);
        assert_eq!(
            style_for("clear").background_clip,
            BackgroundClip::BorderBox
        );
        assert_eq!(style_for("important").background, Color::rgb(255, 0, 0));
    }

    #[test]
    fn current_color_backgrounds_resolve_after_cascade_without_inheriting_background() {
        let document = parse(
            "<style>#color-after { color:red; background-color:currentColor; } #color-before { background-clip:content-box; background:currentColor; color:blue; } #important { color:blue !important; color:red; background:currentColor !important; background-color:yellow; }</style><div id='color-after'></div><div id='color-before'></div><div id='important'></div><div id='parent' style='color:green;background-color:red'><span id='child' style='background:currentColor'></span><span id='child-longhand' style='background-color:currentColor'></span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        assert_eq!(style_for("color-after").background, Color::rgb(255, 0, 0));
        assert_eq!(style_for("color-before").background, Color::rgb(0, 0, 255));
        assert_eq!(
            style_for("color-before").background_clip,
            BackgroundClip::BorderBox
        );
        assert_eq!(style_for("important").color, Color::rgb(0, 0, 255));
        assert_eq!(style_for("important").background, Color::rgb(0, 0, 255));
        assert_eq!(style_for("parent").background, Color::rgb(255, 0, 0));
        assert_eq!(style_for("child").color, Color::rgb(0, 128, 0));
        assert_eq!(style_for("child").background, Color::rgb(0, 128, 0));
        assert_eq!(
            style_for("child-longhand").background,
            Color::rgb(0, 128, 0)
        );
    }

    #[test]
    fn background_color_inherit_uses_parent_value_only_when_explicit() {
        let document = parse(
            "<style>#parent { background-color:red; background-clip:content-box; } #nested { background-color:green; } #before { background-color:blue; background-color:inherit; } #after { background-color:inherit; background-color:blue; } #important { background-color:blue !important; background-color:inherit; } #important-inherit { background-color:blue; background-color:inherit !important; }</style><div id='parent'><span id='inherited' style='background-color:inherit'></span><span id='sibling'></span><div id='nested'><span id='nested-inherited' style='background-color:inherit'></span></div><span id='before'></span><span id='after'></span><span id='important'></span><span id='important-inherit'></span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        assert_eq!(style_for("parent").background, Color::rgb(255, 0, 0));
        assert_eq!(style_for("inherited").background, Color::rgb(255, 0, 0));
        assert_eq!(
            style_for("inherited").background_clip,
            BackgroundClip::BorderBox
        );
        assert_eq!(style_for("sibling").background, Color::TRANSPARENT);
        assert_eq!(style_for("nested").background, Color::rgb(0, 128, 0));
        assert_eq!(
            style_for("nested-inherited").background,
            Color::rgb(0, 128, 0)
        );
        assert_eq!(style_for("before").background, Color::rgb(255, 0, 0));
        assert_eq!(style_for("after").background, Color::rgb(0, 0, 255));
        assert_eq!(style_for("important").background, Color::rgb(0, 0, 255));
        assert_eq!(
            style_for("important-inherit").background,
            Color::rgb(255, 0, 0)
        );
    }

    #[test]
    fn background_color_initial_and_unset_reset_to_transparent_without_changing_clip() {
        let document = parse(
            "<div id='parent' style='background:#123456;background-clip:content-box'><span id='sibling'></span><span id='initial' style='background-clip:padding-box;background-color:initial'></span><span id='unset' style='background-color:blue;background-color:unset;background-clip:content-box'></span><span id='before' style='background-color:initial;background-color:blue;background-clip:padding-box'></span><span id='after' style='background-color:blue;background-color:unset;background-clip:content-box'></span><span id='important' style='background-color:blue!important;background-color:initial;background-clip:padding-box'></span><span id='important-reset' style='background-color:blue;background-color:unset!important;background-clip:content-box'></span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        assert_eq!(style_for("parent").background, Color::rgb(0x12, 0x34, 0x56));
        assert_eq!(style_for("sibling").background, Color::TRANSPARENT);
        assert_eq!(style_for("initial").background, Color::TRANSPARENT);
        assert_eq!(
            style_for("initial").background_clip,
            BackgroundClip::PaddingBox
        );
        assert_eq!(style_for("unset").background, Color::TRANSPARENT);
        assert_eq!(
            style_for("unset").background_clip,
            BackgroundClip::ContentBox
        );
        assert_eq!(style_for("before").background, Color::rgb(0, 0, 255));
        assert_eq!(
            style_for("before").background_clip,
            BackgroundClip::PaddingBox
        );
        assert_eq!(style_for("after").background, Color::TRANSPARENT);
        assert_eq!(
            style_for("after").background_clip,
            BackgroundClip::ContentBox
        );
        assert_eq!(style_for("important").background, Color::rgb(0, 0, 255));
        assert_eq!(
            style_for("important").background_clip,
            BackgroundClip::PaddingBox
        );
        assert_eq!(style_for("important-reset").background, Color::TRANSPARENT);
        assert_eq!(
            style_for("important-reset").background_clip,
            BackgroundClip::ContentBox
        );
    }

    #[test]
    fn background_shorthand_inherit_uses_parent_computed_fields_only_when_explicit() {
        let document = parse(
            "<div id='parent' style='color:green;background:currentColor;background-clip:content-box'><span id='inherited' style='background:inherit'></span><span id='sibling'></span><div id='nested' style='background:blue;background-clip:padding-box'><span id='nested-inherited' style='background:inherit'></span></div><span id='before' style='background:inherit;background-color:blue;background-clip:padding-box'></span><span id='after' style='background-color:blue;background-clip:padding-box;background:inherit'></span><span id='important' style='background-color:blue!important;background-clip:padding-box!important;background:inherit'></span><span id='important-inherit' style='background-color:blue;background-clip:padding-box;background:inherit!important'></span>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        let parent = style_for("parent");
        assert_eq!(parent.background, Color::rgb(0, 128, 0));
        assert_eq!(parent.background_clip, BackgroundClip::ContentBox);

        let inherited = style_for("inherited");
        assert_eq!(inherited.background, parent.background);
        assert_eq!(inherited.background_clip, parent.background_clip);
        assert_eq!(style_for("sibling").background, Color::TRANSPARENT);
        assert_eq!(
            style_for("sibling").background_clip,
            BackgroundClip::BorderBox
        );

        let nested = style_for("nested");
        assert_eq!(nested.background, Color::rgb(0, 0, 255));
        assert_eq!(nested.background_clip, BackgroundClip::PaddingBox);
        let nested_inherited = style_for("nested-inherited");
        assert_eq!(nested_inherited.background, nested.background);
        assert_eq!(nested_inherited.background_clip, nested.background_clip);

        assert_eq!(style_for("before").background, Color::rgb(0, 0, 255));
        assert_eq!(
            style_for("before").background_clip,
            BackgroundClip::PaddingBox
        );
        assert_eq!(style_for("after").background, parent.background);
        assert_eq!(style_for("after").background_clip, parent.background_clip);

        assert_eq!(style_for("important").background, Color::rgb(0, 0, 255));
        assert_eq!(
            style_for("important").background_clip,
            BackgroundClip::PaddingBox
        );
        assert_eq!(style_for("important-inherit").background, parent.background);
        assert_eq!(
            style_for("important-inherit").background_clip,
            parent.background_clip
        );
    }

    #[test]
    fn current_color_body_background_uses_existing_canvas_propagation() {
        let document =
            parse("<style>body { color:#123456; background:currentColor; }</style><p>content</p>")
                .unwrap();
        let styles = compute_styles(&document);
        let body = document
            .node_ids()
            .find(|id| {
                matches!(document.node(*id).map(|node| node.kind()),
                Some(NodeKind::Element(element)) if &*element.tag_name == "body")
            })
            .unwrap();

        assert_eq!(
            styles.canvas_background(&document),
            CanvasBackground {
                color: Color::rgb(0x12, 0x34, 0x56),
                source: Some(body),
            }
        );
    }

    #[test]
    fn current_color_on_color_inherits_through_cascade_and_overrides_link_defaults() {
        let document = parse(
            "<style>#parent { color:red; } #link { color:currentColor; } #before { color:blue; color:currentColor; } #after { color:currentColor; color:blue; } #important { color:blue !important; color:currentColor; } #important-current { color:currentColor !important; color:blue; } input::placeholder { color:red !important; } #field::placeholder { color:currentColor !important; }</style><div id='parent'><a id='link' href='/target'>link</a><span id='before'></span><span id='after'></span><span id='important'></span><span id='important-current'></span><input id='field' style='color:blue' placeholder='hint'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));
        let field = node_with_id(&document, "field");

        assert_eq!(style_for("parent").color, Color::rgb(255, 0, 0));
        assert_eq!(style_for("link").color, Color::rgb(255, 0, 0));
        assert_eq!(style_for("before").color, Color::rgb(255, 0, 0));
        assert_eq!(style_for("after").color, Color::rgb(0, 0, 255));
        assert_eq!(style_for("important").color, Color::rgb(0, 0, 255));
        assert_eq!(style_for("important-current").color, Color::rgb(255, 0, 0));
        assert_eq!(styles.placeholder_color(field), None);
    }

    #[test]
    fn explicit_color_inherit_uses_parent_color_and_cascade_priority() {
        let document = parse(
            "<style>#parent { color:red; } #link { color:inherit; } #before { color:blue; color:inherit; } #after { color:inherit; color:blue; } #important { color:blue !important; color:inherit; } #important-inherit { color:blue; color:inherit !important; } input::placeholder { color:red !important; } #field::placeholder { color:inherit !important; }</style><div id='parent'><a id='link' href='/target'>link</a><span id='before'></span><span id='after'></span><span id='important'></span><span id='important-inherit'></span><input id='field' style='color:blue' placeholder='hint'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));
        let field = node_with_id(&document, "field");

        assert_eq!(style_for("parent").color, Color::rgb(255, 0, 0));
        assert_eq!(style_for("link").color, Color::rgb(255, 0, 0));
        assert_eq!(style_for("before").color, Color::rgb(255, 0, 0));
        assert_eq!(style_for("after").color, Color::rgb(0, 0, 255));
        assert_eq!(style_for("important").color, Color::rgb(0, 0, 255));
        assert_eq!(style_for("important-inherit").color, Color::rgb(255, 0, 0));
        assert_eq!(style_for("field").color, Color::rgb(0, 0, 255));
        assert_eq!(
            styles.placeholder_color(field),
            None,
            "the more specific inherit rule wins over red and resolves to the control color"
        );
    }

    #[test]
    fn per_side_border_colors_resolve_current_color_and_cascade_atomically() {
        let document = parse(
            "<style>#per-side { border-color:red blue green; border-left-color:currentColor; border-right-color:yellow !important; border-right-color:purple; color:#123456; } #uniform-reset { color:#123456; border-color:red green blue yellow; border:2px solid; } #four-sides { border-color:red green blue white; border-top-color:purple; }</style><div id='per-side'></div><div id='uniform-reset'></div><div id='four-sides'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        assert_eq!(
            style_for("per-side").border.colors,
            [
                Color::rgb(255, 0, 0),
                Color::rgb(255, 255, 0),
                Color::rgb(0, 128, 0),
                Color::rgb(18, 52, 86),
            ]
        );
        assert_eq!(
            style_for("uniform-reset").border.colors,
            [Color::rgb(18, 52, 86); 4]
        );
        assert_eq!(
            style_for("four-sides").border.colors,
            [
                Color::rgb(128, 0, 128),
                Color::rgb(0, 128, 0),
                Color::rgb(0, 0, 255),
                Color::rgb(255, 255, 255),
            ]
        );
    }

    #[test]
    fn border_color_css_wide_resets_preserve_other_fields_and_follow_cascade() {
        let red = Color::rgb(255, 0, 0);
        let green = Color::rgb(0, 128, 0);
        let purple = Color::rgb(128, 0, 128);
        let white = Color::rgb(255, 255, 255);
        let blue = Color::rgb(0, 0, 255);
        let document = parse(
            "<style>#reset { border-width:1px 2px 3px 4px; border-style:solid hidden solid none; border-color:red; border-color:initial; color:#123456; } #side { border-width:5px 6px 7px 8px; border-style:none solid hidden solid; border-color:red blue green yellow; border-right-color:unset; color:#654321; } #order-reset-first { border-color:initial; border-color:purple; color:white; } #order-reset-last { border-color:purple; border-color:unset; color:white; } #important-color { border-color:red !important; border-color:initial; color:blue; } #important-reset { border-color:red; border-color:unset !important; color:blue; }</style><div id='reset'></div><div id='side'></div><div id='order-reset-first'></div><div id='order-reset-last'></div><div id='important-color'></div><div id='important-reset'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target)).border;

        let reset = style_for("reset");
        assert_eq!(reset.colors, [Color::rgb(18, 52, 86); 4]);
        assert_eq!(reset.widths, [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(
            reset.styles,
            [
                BorderStyle::Solid,
                BorderStyle::Hidden,
                BorderStyle::Solid,
                BorderStyle::None
            ]
        );

        let side = style_for("side");
        assert_eq!(
            side.colors,
            [red, Color::rgb(101, 67, 33), green, Color::rgb(255, 255, 0)]
        );
        assert_eq!(side.widths, [5.0, 6.0, 7.0, 8.0]);
        assert_eq!(
            side.styles,
            [
                BorderStyle::None,
                BorderStyle::Solid,
                BorderStyle::Hidden,
                BorderStyle::Solid
            ]
        );
        assert_eq!(style_for("order-reset-first").colors, [purple; 4]);
        assert_eq!(style_for("order-reset-last").colors, [white; 4]);
        assert_eq!(style_for("important-color").colors, [red; 4]);
        assert_eq!(style_for("important-reset").colors, [blue; 4]);
    }

    #[test]
    fn border_style_css_wide_resets_preserve_other_fields_and_follow_cascade() {
        let red = Color::rgb(255, 0, 0);
        let green = Color::rgb(0, 128, 0);
        let blue = Color::rgb(0, 0, 255);
        let yellow = Color::rgb(255, 255, 0);
        let purple = Color::rgb(128, 0, 128);
        let document = parse(
            "<style>#reset { border-width:1px 2px 3px 4px; border-style:solid hidden solid none; border-color:red; border-style:initial; } #side { border-width:5px 6px 7px 8px; border-style:solid hidden none solid; border-color:red green blue yellow; border-left-style:unset; } #order-reset-first { border-style:initial; border-style:solid; } #order-reset-last { border-style:solid; border-style:unset; } #important-style { border-style:solid !important; border-style:unset; } #important-reset { border-style:solid; border-style:unset !important; } #shorthand-reset { border:6px solid purple; border-style:unset; }</style><div id='reset'></div><div id='side'></div><div id='order-reset-first'></div><div id='order-reset-last'></div><div id='important-style'></div><div id='important-reset'></div><div id='shorthand-reset'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target)).border;

        let reset = style_for("reset");
        assert_eq!(reset.styles, [BorderStyle::None; 4]);
        assert_eq!(reset.widths, [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(reset.colors, [red; 4]);
        assert_eq!(reset.used_widths(), [0.0; 4]);

        let side = style_for("side");
        assert_eq!(
            side.styles,
            [
                BorderStyle::Solid,
                BorderStyle::Hidden,
                BorderStyle::None,
                BorderStyle::None,
            ]
        );
        assert_eq!(side.widths, [5.0, 6.0, 7.0, 8.0]);
        assert_eq!(side.colors, [red, green, blue, yellow]);
        assert_eq!(side.used_widths(), [5.0, 0.0, 0.0, 0.0]);

        assert_eq!(
            style_for("order-reset-first").styles,
            [BorderStyle::Solid; 4]
        );
        assert_eq!(style_for("order-reset-last").styles, [BorderStyle::None; 4]);
        assert_eq!(style_for("important-style").styles, [BorderStyle::Solid; 4]);
        assert_eq!(style_for("important-reset").styles, [BorderStyle::None; 4]);

        let shorthand_reset = style_for("shorthand-reset");
        assert_eq!(shorthand_reset.styles, [BorderStyle::None; 4]);
        assert_eq!(shorthand_reset.widths, [6.0; 4]);
        assert_eq!(shorthand_reset.colors, [purple; 4]);
        assert_eq!(shorthand_reset.used_widths(), [0.0; 4]);
    }

    #[test]
    fn border_width_css_wide_resets_preserve_other_fields_and_follow_cascade() {
        let red = Color::rgb(255, 0, 0);
        let green = Color::rgb(0, 128, 0);
        let blue = Color::rgb(0, 0, 255);
        let yellow = Color::rgb(255, 255, 0);
        let purple = Color::rgb(128, 0, 128);
        let document = parse(
            "<style>#reset { border-width:1px 2px 3px 4px; border-style:solid; border-color:red; border-width:initial; } #side { border-width:5px 6px 7px 8px; border-style:solid hidden solid solid; border-color:red green blue yellow; border-top-width:unset; } #order-reset-first { border-width:initial; border-width:4px; } #order-reset-last { border-width:4px; border-width:unset; } #important-width { border-width:4px !important; border-width:unset; } #important-reset { border-width:4px; border-width:unset !important; } #shorthand-reset { border:6px solid purple; border-width:unset; }</style><div id='reset'></div><div id='side'></div><div id='order-reset-first'></div><div id='order-reset-last'></div><div id='important-width'></div><div id='important-reset'></div><div id='shorthand-reset'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target)).border;

        let reset = style_for("reset");
        assert_eq!(reset.widths, [3.0; 4]);
        assert_eq!(reset.styles, [BorderStyle::Solid; 4]);
        assert_eq!(reset.colors, [red; 4]);
        assert_eq!(reset.used_widths(), [3.0; 4]);

        let side = style_for("side");
        assert_eq!(side.widths, [3.0, 6.0, 7.0, 8.0]);
        assert_eq!(
            side.styles,
            [
                BorderStyle::Solid,
                BorderStyle::Hidden,
                BorderStyle::Solid,
                BorderStyle::Solid,
            ]
        );
        assert_eq!(side.colors, [red, green, blue, yellow]);
        assert_eq!(side.used_widths(), [3.0, 0.0, 7.0, 8.0]);

        assert_eq!(style_for("order-reset-first").widths, [4.0; 4]);
        assert_eq!(style_for("order-reset-last").widths, [3.0; 4]);
        assert_eq!(style_for("important-width").widths, [4.0; 4]);
        assert_eq!(style_for("important-reset").widths, [3.0; 4]);

        let shorthand_reset = style_for("shorthand-reset");
        assert_eq!(shorthand_reset.widths, [3.0; 4]);
        assert_eq!(shorthand_reset.styles, [BorderStyle::Solid; 4]);
        assert_eq!(shorthand_reset.colors, [purple; 4]);
        assert_eq!(shorthand_reset.used_widths(), [3.0; 4]);
    }

    #[test]
    fn border_width_inherit_copies_parent_computed_sides_and_follows_cascade() {
        let purple = Color::rgb(128, 0, 128);
        let orange = Color::rgb(255, 165, 0);
        let black = Color::rgb(0, 0, 0);
        let white = Color::rgb(255, 255, 255);
        let document = parse(
            "<html id='root' style='border-width:inherit'><body><div id='parent' style='border-width:7px 8px 9px 10px;border-style:solid hidden none solid;border-color:red green blue yellow'><div id='all' style='border-width:inherit;border-style:solid;border-color:purple orange black white'></div><div id='top' style='border-width:1px 2px 3px 4px;border-style:solid;border-top-width:inherit'></div><div id='right' style='border-width:1px 2px 3px 4px;border-style:solid;border-right-width:inherit'></div><div id='bottom' style='border-width:1px 2px 3px 4px;border-style:solid;border-bottom-width:inherit'></div><div id='left' style='border-width:1px 2px 3px 4px;border-style:solid;border-left-width:inherit'></div><div id='order-before' style='border-width:inherit;border-width:1px'></div><div id='order-after' style='border-width:1px;border-width:inherit'></div><div id='important-before' style='border-width:1px !important;border-width:inherit'></div><div id='important-after' style='border-width:1px;border-width:inherit !important'></div><div id='side-important-before' style='border-top-width:1px !important;border-top-width:inherit'></div><div id='side-important-after' style='border-top-width:1px;border-top-width:inherit !important'></div><div id='default'></div></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let border_for = |target: &str| styles.get(node_with_id(&document, target)).border;
        let inherited = [7.0, 0.0, 0.0, 10.0];
        let child = [1.0, 2.0, 3.0, 4.0];

        assert_eq!(border_for("root").widths, [3.0; 4]);
        assert_eq!(border_for("root").used_widths(), [0.0; 4]);
        assert_eq!(border_for("all").widths, inherited);
        assert_eq!(border_for("all").used_widths(), inherited);
        assert_eq!(border_for("all").styles, [BorderStyle::Solid; 4]);
        assert_eq!(border_for("all").colors, [purple, orange, black, white]);
        assert_eq!(
            border_for("top").widths,
            [inherited[0], child[1], child[2], child[3]]
        );
        assert_eq!(
            border_for("right").widths,
            [child[0], inherited[1], child[2], child[3]]
        );
        assert_eq!(
            border_for("bottom").widths,
            [child[0], child[1], inherited[2], child[3]]
        );
        assert_eq!(
            border_for("left").widths,
            [child[0], child[1], child[2], inherited[3]]
        );
        assert_eq!(border_for("order-before").widths, [1.0; 4]);
        assert_eq!(border_for("order-after").widths, inherited);
        assert_eq!(border_for("important-before").widths, [1.0; 4]);
        assert_eq!(border_for("important-after").widths, inherited);
        assert_eq!(border_for("side-important-before").widths[0], 1.0);
        assert_eq!(border_for("side-important-after").widths[0], inherited[0]);
        assert_eq!(border_for("default").widths, [3.0; 4]);
    }

    #[test]
    fn border_shorthand_css_wide_resets_expand_initial_values_and_follow_cascade() {
        let red = Color::rgb(255, 0, 0);
        let blue = Color::rgb(0, 0, 255);
        let green = Color::rgb(0, 128, 0);
        let document = parse(
            "<style>#reset { color:#123456; border:4px solid red; border:initial; } #side-reset { color:#654321; border:4px solid red; border-top:unset; } #side-control { color:#654321; border:4px solid red; border-top:none; } #order-first { border:unset; border:2px solid green; } #order-last { color:#123456; border:2px solid green; border:unset; } #important-first { border:4px solid red !important; border:unset; } #important-last { color:#123456; border:4px solid red; border:unset !important; } #side-important-first { border:4px solid red; border-top:1px solid blue !important; border-top:unset; } #side-important-last { color:#123456; border:4px solid red; border-top:1px solid blue; border-top:unset !important; }</style><div id='reset'></div><div id='side-reset'></div><div id='side-control'></div><div id='order-first'></div><div id='order-last'></div><div id='important-first'></div><div id='important-last'></div><div id='side-important-first'></div><div id='side-important-last'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target)).border;

        let reset = style_for("reset");
        assert_eq!(reset.widths, [3.0; 4]);
        assert_eq!(reset.styles, [BorderStyle::None; 4]);
        assert_eq!(reset.colors, [Color::rgb(18, 52, 86); 4]);
        assert_eq!(reset.used_widths(), [0.0; 4]);

        let side_reset = style_for("side-reset");
        let side_control = style_for("side-control");
        assert_eq!(side_reset.widths, side_control.widths);
        assert_eq!(side_reset.styles, side_control.styles);
        assert_eq!(side_reset.colors, side_control.colors);
        assert_eq!(side_reset.widths, [3.0, 4.0, 4.0, 4.0]);
        assert_eq!(
            side_reset.styles,
            [
                BorderStyle::None,
                BorderStyle::Solid,
                BorderStyle::Solid,
                BorderStyle::Solid
            ]
        );
        assert_eq!(side_reset.colors, [Color::rgb(101, 67, 33), red, red, red]);
        assert_eq!(side_reset.used_widths(), [0.0, 4.0, 4.0, 4.0]);

        let order_first = style_for("order-first");
        assert_eq!(order_first.widths, [2.0; 4]);
        assert_eq!(order_first.styles, [BorderStyle::Solid; 4]);
        assert_eq!(order_first.colors, [green; 4]);
        let order_last = style_for("order-last");
        assert_eq!(order_last.widths, [3.0; 4]);
        assert_eq!(order_last.styles, [BorderStyle::None; 4]);
        assert_eq!(order_last.colors, [Color::rgb(18, 52, 86); 4]);

        let important_first = style_for("important-first");
        assert_eq!(important_first.widths, [4.0; 4]);
        assert_eq!(important_first.styles, [BorderStyle::Solid; 4]);
        assert_eq!(important_first.colors, [red; 4]);
        let important_last = style_for("important-last");
        assert_eq!(important_last.widths, [3.0; 4]);
        assert_eq!(important_last.styles, [BorderStyle::None; 4]);
        assert_eq!(important_last.colors, [Color::rgb(18, 52, 86); 4]);

        let side_important_first = style_for("side-important-first");
        assert_eq!(side_important_first.widths[0], 1.0);
        assert_eq!(side_important_first.styles[0], BorderStyle::Solid);
        assert_eq!(side_important_first.colors[0], blue);
        let side_important_last = style_for("side-important-last");
        assert_eq!(side_important_last.widths, [3.0, 4.0, 4.0, 4.0]);
        assert_eq!(side_important_last.styles[0], BorderStyle::None);
        assert_eq!(side_important_last.colors[0], Color::rgb(18, 52, 86));
        assert_eq!(side_important_last.styles[1..], [BorderStyle::Solid; 3]);
        assert_eq!(side_important_last.colors[1..], [red; 3]);
    }

    #[test]
    fn border_shorthand_inherit_copies_parent_computed_values_and_follows_cascade() {
        let parent_color = Color::rgb(17, 34, 51);
        let green = Color::rgb(0, 128, 0);
        let blue = Color::rgb(0, 0, 255);
        let yellow = Color::rgb(255, 255, 0);
        let purple = Color::rgb(128, 0, 128);
        let orange = Color::rgb(255, 165, 0);
        let black = Color::rgb(0, 0, 0);
        let white = Color::rgb(255, 255, 255);
        let document = parse(
            "<html id='root' style='color:#abcdef;border:inherit;border-right:4px solid red;border-left:inherit'><body><div id='parent' style='color:#112233;border-width:7px 8px 9px 10px;border-style:solid hidden none solid;border-color:currentColor green blue yellow'><div id='all' style='color:#654321;border:2px solid purple;border:inherit'></div><div id='top' style='border-width:2px 11px 12px 13px;border-style:hidden solid none solid;border-color:purple orange black white;border-top:inherit'></div><div id='right' style='border-width:2px 11px 12px 13px;border-style:hidden solid none solid;border-color:purple orange black white;border-right:inherit'></div><div id='bottom' style='border-width:2px 11px 12px 13px;border-style:hidden solid none solid;border-color:purple orange black white;border-bottom:inherit'></div><div id='left' style='border-width:2px 11px 12px 13px;border-style:hidden solid none solid;border-color:purple orange black white;border-left:inherit'></div><div id='order-first' style='border:inherit;border:2px solid green'></div><div id='order-last' style='border:2px solid green;border:inherit'></div><div id='important-first' style='border:2px solid green !important;border:inherit'></div><div id='important-last' style='border:2px solid green;border:inherit !important'></div><div id='side-important-first' style='border-top:2px solid green !important;border-top:inherit'></div><div id='side-important-last' style='border-top:2px solid green;border-top:inherit !important'></div></div><div id='root-reset' style='color:#abcdef;border:2px solid red;border:inherit'></div><div id='body-side' style='color:#abcdef;border:4px solid red;border-left:inherit'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let border_for = |target: &str| styles.get(node_with_id(&document, target)).border;
        let parent_widths = [7.0, 8.0, 9.0, 10.0];
        let parent_styles = [
            BorderStyle::Solid,
            BorderStyle::Hidden,
            BorderStyle::None,
            BorderStyle::Solid,
        ];
        let parent_colors = [parent_color, green, blue, yellow];

        let root = border_for("root");
        assert_eq!(root.widths, [3.0, 4.0, 3.0, 3.0]);
        assert_eq!(
            root.styles,
            [
                BorderStyle::None,
                BorderStyle::Solid,
                BorderStyle::None,
                BorderStyle::None
            ]
        );
        assert_eq!(
            root.colors,
            [
                Color::rgb(171, 205, 239),
                Color::rgb(255, 0, 0),
                Color::rgb(171, 205, 239),
                Color::rgb(171, 205, 239)
            ]
        );

        let all = border_for("all");
        assert_eq!(all.widths, parent_widths);
        assert_eq!(all.styles, parent_styles);
        assert_eq!(all.colors, parent_colors);

        let side_expectations = [
            (
                "top",
                [7.0, 11.0, 12.0, 13.0],
                [
                    BorderStyle::Solid,
                    BorderStyle::Solid,
                    BorderStyle::None,
                    BorderStyle::Solid,
                ],
                [parent_color, orange, black, white],
            ),
            (
                "right",
                [2.0, 8.0, 12.0, 13.0],
                [
                    BorderStyle::Hidden,
                    BorderStyle::Hidden,
                    BorderStyle::None,
                    BorderStyle::Solid,
                ],
                [purple, green, black, white],
            ),
            (
                "bottom",
                [2.0, 11.0, 9.0, 13.0],
                [
                    BorderStyle::Hidden,
                    BorderStyle::Solid,
                    BorderStyle::None,
                    BorderStyle::Solid,
                ],
                [purple, orange, blue, white],
            ),
            (
                "left",
                [2.0, 11.0, 12.0, 10.0],
                [
                    BorderStyle::Hidden,
                    BorderStyle::Solid,
                    BorderStyle::None,
                    BorderStyle::Solid,
                ],
                [purple, orange, black, yellow],
            ),
        ];
        for (target, widths, styles, colors) in side_expectations {
            let border = border_for(target);
            assert_eq!(border.widths, widths, "{target} width");
            assert_eq!(border.styles, styles, "{target} style");
            assert_eq!(border.colors, colors, "{target} color");
        }

        let order_first = border_for("order-first");
        assert_eq!(order_first.widths, [2.0; 4]);
        assert_eq!(order_first.styles, [BorderStyle::Solid; 4]);
        assert_eq!(order_first.colors, [green; 4]);
        let order_last = border_for("order-last");
        assert_eq!(order_last.widths, parent_widths);
        assert_eq!(order_last.styles, parent_styles);
        assert_eq!(order_last.colors, parent_colors);

        let important_first = border_for("important-first");
        assert_eq!(important_first.widths, [2.0; 4]);
        assert_eq!(important_first.styles, [BorderStyle::Solid; 4]);
        assert_eq!(important_first.colors, [green; 4]);
        let important_last = border_for("important-last");
        assert_eq!(important_last.widths, parent_widths);
        assert_eq!(important_last.styles, parent_styles);
        assert_eq!(important_last.colors, parent_colors);
        assert_eq!(border_for("side-important-first").widths[0], 2.0);
        assert_eq!(border_for("side-important-first").colors[0], green);
        assert_eq!(border_for("side-important-last").widths[0], 7.0);
        assert_eq!(border_for("side-important-last").colors[0], parent_color);

        let root_reset = border_for("root-reset");
        assert_eq!(root_reset.widths, [3.0; 4]);
        assert_eq!(root_reset.styles, [BorderStyle::None; 4]);
        assert_eq!(root_reset.colors, [Color::rgb(171, 205, 239); 4]);
        let root_side = border_for("body-side");
        assert_eq!(root_side.widths, [4.0, 4.0, 4.0, 3.0]);
        assert_eq!(
            root_side.styles,
            [
                BorderStyle::Solid,
                BorderStyle::Solid,
                BorderStyle::Solid,
                BorderStyle::None
            ]
        );
        assert_eq!(
            root_side.colors,
            [
                Color::rgb(255, 0, 0),
                Color::rgb(255, 0, 0),
                Color::rgb(255, 0, 0),
                Color::rgb(171, 205, 239)
            ]
        );
    }

    #[test]
    fn border_color_inherit_copies_parent_computed_colors_only() {
        let red = Color::rgb(255, 0, 0);
        let green = Color::rgb(0, 128, 0);
        let blue = Color::rgb(0, 0, 255);
        let yellow = Color::rgb(255, 255, 0);
        let purple = Color::rgb(128, 0, 128);
        let document = parse(
            "<html id='root' style='color:#abcdef;border-color:inherit'><body><div id='parent' style='color:#112233;border-width:7px 8px 9px 10px;border-style:solid hidden none solid;border-color:red green blue yellow'><div id='child' style='color:#654321;border-width:2px 3px 4px 5px;border-style:none solid hidden solid;border-color:inherit'></div><div id='top' style='border-color:orange purple teal gray;border-top-color:inherit'></div><div id='right' style='border-color:orange purple teal gray;border-right-color:inherit'></div><div id='bottom' style='border-color:orange purple teal gray;border-bottom-color:inherit'></div><div id='left' style='border-color:orange purple teal gray;border-left-color:inherit'></div><div id='order-first' style='border-color:inherit;border-color:purple'></div><div id='order-last' style='border-color:purple;border-color:inherit'></div><div id='important-explicit' style='border-color:red !important;border-color:inherit'></div><div id='important-inherit' style='border-color:red;border-color:inherit !important'></div></div><div id='current-parent' style='color:#123456;border-color:currentColor'><div id='current-child' style='color:#654321;border-color:inherit'></div></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        assert_eq!(
            style_for("root").border.colors,
            [Color::rgb(171, 205, 239); 4]
        );
        let child = style_for("child");
        assert_eq!(child.border.colors, [red, green, blue, yellow]);
        assert_eq!(child.border.widths, [2.0, 3.0, 4.0, 5.0]);
        assert_eq!(
            child.border.styles,
            [
                BorderStyle::None,
                BorderStyle::Solid,
                BorderStyle::Hidden,
                BorderStyle::Solid
            ]
        );

        assert_eq!(
            style_for("top").border.colors,
            [
                red,
                Color::rgb(128, 0, 128),
                Color::rgb(0, 128, 128),
                Color::rgb(128, 128, 128)
            ]
        );
        assert_eq!(
            style_for("right").border.colors,
            [
                Color::rgb(255, 165, 0),
                green,
                Color::rgb(0, 128, 128),
                Color::rgb(128, 128, 128)
            ]
        );
        assert_eq!(
            style_for("bottom").border.colors,
            [
                Color::rgb(255, 165, 0),
                purple,
                blue,
                Color::rgb(128, 128, 128)
            ]
        );
        assert_eq!(
            style_for("left").border.colors,
            [
                Color::rgb(255, 165, 0),
                purple,
                Color::rgb(0, 128, 128),
                yellow
            ]
        );
        assert_eq!(style_for("order-first").border.colors, [purple; 4]);
        assert_eq!(
            style_for("order-last").border.colors,
            [red, green, blue, yellow]
        );
        assert_eq!(style_for("important-explicit").border.colors, [red; 4]);
        assert_eq!(
            style_for("important-inherit").border.colors,
            [red, green, blue, yellow]
        );
        assert_eq!(
            style_for("current-child").border.colors,
            [Color::rgb(18, 52, 86); 4]
        );
    }

    #[test]
    fn hidden_border_style_uses_zero_width_and_respects_cascade() {
        let document = parse(
            "<style>#longhand { border: thick solid red; border-style: HIDDEN; } #shorthand { border-style:hidden; border:thin hidden blue; } #important { border-style:hidden !important; border:thick solid green; } #later { border-style:hidden; border-style:solid; }</style><div id='longhand'></div><div id='shorthand'></div><div id='important'></div><div id='later'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node).border
        };

        let longhand = style_for("longhand");
        assert_eq!(longhand.widths, [5.0; 4]);
        assert_eq!(longhand.styles, [BorderStyle::Hidden; 4]);
        assert_eq!(longhand.used_widths(), [0.0; 4]);

        let shorthand = style_for("shorthand");
        assert_eq!(shorthand.widths, [1.0; 4]);
        assert_eq!(shorthand.styles, [BorderStyle::Hidden; 4]);
        assert_eq!(shorthand.colors, [Color::rgb(0, 0, 255); 4]);
        assert_eq!(shorthand.used_widths(), [0.0; 4]);

        let important = style_for("important");
        assert_eq!(important.widths, [5.0; 4]);
        assert_eq!(important.styles, [BorderStyle::Hidden; 4]);
        assert_eq!(important.used_widths(), [0.0; 4]);

        let later = style_for("later");
        assert_eq!(later.styles, [BorderStyle::Solid; 4]);
        assert_eq!(later.used_widths(), [3.0; 4]);
    }

    #[test]
    fn per_side_border_styles_cascade_with_shorthands_and_importance() {
        let document = parse(
            "<style>#sides { border-style:none; border:2px solid red; border-style:hidden solid none; border-right-style:hidden; border-left-style:solid !important; } #shorthand-later { border-top-style:hidden; border:hidden; } #important-side { border-left-style:hidden !important; border:solid; } #used-widths { border-width:2px 3px 4px 5px; border-style:hidden solid none solid; }</style><div id='sides'></div><div id='shorthand-later'></div><div id='important-side'></div><div id='used-widths'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node).border
        };

        assert_eq!(
            style_for("sides").styles,
            [
                BorderStyle::Hidden,
                BorderStyle::Hidden,
                BorderStyle::None,
                BorderStyle::Solid,
            ]
        );
        assert_eq!(
            style_for("shorthand-later").styles,
            [BorderStyle::Hidden; 4]
        );
        assert_eq!(
            style_for("important-side").styles,
            [
                BorderStyle::Solid,
                BorderStyle::Solid,
                BorderStyle::Solid,
                BorderStyle::Hidden,
            ]
        );
        let used_widths = style_for("used-widths").used_widths();
        assert_eq!(used_widths, [0.0, 3.0, 0.0, 5.0]);
    }

    #[test]
    fn border_style_inherit_copies_parent_sides_and_follows_cascade() {
        let document = parse(
            "<html id='root' style='border-style:inherit'><body><div id='parent' style='border-width:7px 8px 9px 10px;border-style:solid hidden none solid;border-color:red green blue yellow'><div id='all' style='border-width:2px 3px 4px 5px;border-style:none solid hidden none;border-color:purple orange black white;border-style:inherit'></div><div id='top' style='border-style:none solid hidden none;border-top-style:inherit'></div><div id='right' style='border-style:none solid hidden none;border-right-style:inherit'></div><div id='bottom' style='border-style:none solid hidden none;border-bottom-style:inherit'></div><div id='left' style='border-style:none solid hidden none;border-left-style:inherit'></div><div id='order-before' style='border-style:inherit;border-style:solid'></div><div id='order-after' style='border-style:solid;border-style:inherit'></div><div id='important-before' style='border-style:solid !important;border-style:inherit'></div><div id='important-after' style='border-style:solid;border-style:inherit !important'></div><div id='side-important-before' style='border-top-style:hidden !important;border-top-style:inherit'></div><div id='side-important-after' style='border-top-style:hidden;border-top-style:inherit !important'></div></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let border_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node).border
        };
        let parent = [
            BorderStyle::Solid,
            BorderStyle::Hidden,
            BorderStyle::None,
            BorderStyle::Solid,
        ];
        let child = [
            BorderStyle::None,
            BorderStyle::Solid,
            BorderStyle::Hidden,
            BorderStyle::None,
        ];

        assert_eq!(border_for("root").styles, [BorderStyle::None; 4]);
        assert_eq!(border_for("all").styles, parent);
        assert_eq!(border_for("all").widths, [2.0, 3.0, 4.0, 5.0]);
        assert_eq!(
            border_for("all").colors,
            [
                Color::rgb(128, 0, 128),
                Color::rgb(255, 165, 0),
                Color::rgb(0, 0, 0),
                Color::rgb(255, 255, 255),
            ]
        );
        assert_eq!(
            border_for("top").styles,
            [parent[0], child[1], child[2], child[3]]
        );
        assert_eq!(
            border_for("right").styles,
            [child[0], parent[1], child[2], child[3]]
        );
        assert_eq!(
            border_for("bottom").styles,
            [child[0], child[1], parent[2], child[3]]
        );
        assert_eq!(
            border_for("left").styles,
            [child[0], child[1], child[2], parent[3]]
        );
        assert_eq!(border_for("order-before").styles, [BorderStyle::Solid; 4]);
        assert_eq!(border_for("order-after").styles, parent);
        assert_eq!(
            border_for("important-before").styles,
            [BorderStyle::Solid; 4]
        );
        assert_eq!(border_for("important-after").styles, parent);
        assert_eq!(
            border_for("side-important-before").styles[0],
            BorderStyle::Hidden
        );
        assert_eq!(border_for("side-important-after").styles[0], parent[0]);
    }

    #[test]
    fn border_shorthand_resets_omissions_and_respects_cascade_order_and_importance() {
        let document = parse(
            "<style>#longhand-wins { border: 1px solid red; border-width: 2px; border-style: none; border-color: blue; } #shorthand-wins { border-width: 2px; border-color: blue; border-style: none; border: 4px solid green; } #important-shorthand { border: 5px solid red !important; border-width: 2px; } #important-longhand { border: 5px solid red; border-width: 2px !important; }</style><div id='longhand-wins'></div><div id='shorthand-wins'></div><div id='important-shorthand'></div><div id='important-longhand'></div><div id='current' style='color:#123456;border:solid'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        let longhand_wins = style_for("longhand-wins").border;
        assert_eq!(longhand_wins.widths, [2.0; 4]);
        assert_eq!(longhand_wins.styles, [BorderStyle::None; 4]);
        assert_eq!(longhand_wins.colors, [Color::rgb(0, 0, 255); 4]);

        let shorthand_wins = style_for("shorthand-wins").border;
        assert_eq!(shorthand_wins.widths, [4.0; 4]);
        assert_eq!(shorthand_wins.styles, [BorderStyle::Solid; 4]);
        assert_eq!(shorthand_wins.colors, [Color::rgb(0, 128, 0); 4]);

        let important_shorthand = style_for("important-shorthand").border;
        assert_eq!(important_shorthand.widths, [5.0; 4]);
        assert_eq!(important_shorthand.styles, [BorderStyle::Solid; 4]);
        assert_eq!(important_shorthand.colors, [Color::rgb(255, 0, 0); 4]);

        let important_longhand = style_for("important-longhand").border;
        assert_eq!(important_longhand.widths, [2.0; 4]);
        assert_eq!(important_longhand.styles, [BorderStyle::Solid; 4]);
        assert_eq!(important_longhand.colors, [Color::rgb(255, 0, 0); 4]);

        let current = style_for("current");
        assert_eq!(current.border.widths, [3.0; 4]);
        assert_eq!(current.border.styles, [BorderStyle::Solid; 4]);
        assert_eq!(current.border.colors, [Color::rgb(18, 52, 86); 4]);
    }

    #[test]
    fn physical_border_shorthands_reset_one_side_and_respect_cascade_order_and_importance() {
        let document = parse(
            "<style>#sides { border:5px solid blue; border-top:rgb(1, 2, 3) solid 2px; border-right:currentColor 0; border-bottom:solid; border-left:red; color:#123456; } #order { border-top:1px solid red; border-top:7px hidden blue; border-top-width:2px; border-top-style:solid; border-top-color:yellow; } #later { border:4px solid green; border-left:1px hidden currentColor; color:#123456; } #important { border-top:5px solid red !important; border-top-width:2px; border-top-color:blue !important; border:8px hidden green; }</style><div id='sides'></div><div id='order'></div><div id='later'></div><div id='important'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node).border
        };

        let sides = style_for("sides");
        assert_eq!(sides.widths, [2.0, 0.0, 3.0, 3.0]);
        assert_eq!(
            sides.styles,
            [
                BorderStyle::Solid,
                BorderStyle::None,
                BorderStyle::Solid,
                BorderStyle::None,
            ]
        );
        assert_eq!(
            sides.colors,
            [
                Color::rgb(1, 2, 3),
                Color::rgb(18, 52, 86),
                Color::rgb(18, 52, 86),
                Color::rgb(255, 0, 0),
            ]
        );

        let order = style_for("order");
        assert_eq!(order.widths[0], 2.0);
        assert_eq!(order.styles[0], BorderStyle::Solid);
        assert_eq!(order.colors[0], Color::rgb(255, 255, 0));

        let later = style_for("later");
        assert_eq!(later.widths, [4.0, 4.0, 4.0, 1.0]);
        assert_eq!(
            later.styles,
            [
                BorderStyle::Solid,
                BorderStyle::Solid,
                BorderStyle::Solid,
                BorderStyle::Hidden,
            ]
        );
        assert_eq!(later.colors[3], Color::rgb(18, 52, 86));

        let important = style_for("important");
        assert_eq!(important.widths[0], 5.0);
        assert_eq!(important.styles[0], BorderStyle::Solid);
        assert_eq!(important.colors[0], Color::rgb(0, 0, 255));
    }

    #[test]
    fn per_side_border_widths_cascade_with_shorthands_and_importance() {
        let document = parse(
            "<style>#sides { border-width: 5px; border: 4px solid red; border-top-width: 1px; border-right-width: 2px; border-bottom-width: 0; border-left-width: 3px !important; } #shorthand-later { border-top-width: 1px; border: 4px solid blue; } #important-side { border-left-width: 3px !important; border: 4px solid green; } #keyword { border-width: thin medium thick; border-right-width: thick !important; border: medium solid orange; } #keyword-shorthand { border: thick solid blue; }</style><div id='sides'></div><div id='shorthand-later'></div><div id='important-side'></div><div id='keyword'></div><div id='keyword-shorthand'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        let sides = style_for("sides").border;
        assert_eq!(sides.widths, [1.0, 2.0, 0.0, 3.0]);
        assert_eq!(sides.styles, [BorderStyle::Solid; 4]);
        assert_eq!(sides.colors, [Color::rgb(255, 0, 0); 4]);

        assert_eq!(style_for("shorthand-later").border.widths, [4.0; 4]);
        assert_eq!(
            style_for("important-side").border.widths,
            [4.0, 4.0, 4.0, 3.0]
        );
        assert_eq!(style_for("keyword").border.widths, [3.0, 5.0, 3.0, 3.0]);
        assert_eq!(
            style_for("keyword").border.colors,
            [Color::rgb(255, 165, 0); 4]
        );
        assert_eq!(style_for("keyword-shorthand").border.widths, [5.0; 4]);
    }

    #[test]
    fn font_relative_border_widths_use_final_element_and_root_font_sizes() {
        let document = parse(
            "<html id='root' style='font-size:20px;border-style:solid;border-width:1em 1rem'><body id='parent' style='font-size:10px;border-style:solid;border-width:1em 2rem 3em 4rem'><div id='child' style='font-size:30px;border:1em solid blue;border-left-width:2em'></div><div id='cascade' style='font-size:30px;border-width:1em 1rem 2em 3rem;border-top-width:2rem;border-top-width:3em !important;border-right-width:4em !important;border-right-width:5rem'></div><div id='overflow' style='font-size:3e38px;border-style:solid;border-top-width:5px;border-top-width:2em'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let border_for = |target: &str| styles.get(node_with_id(&document, target)).border;

        assert_eq!(border_for("root").widths, [20.0; 4]);
        assert_eq!(border_for("parent").widths, [10.0, 40.0, 30.0, 80.0]);
        assert_eq!(border_for("child").widths, [30.0, 30.0, 30.0, 60.0]);
        assert_eq!(border_for("cascade").widths, [90.0, 120.0, 60.0, 60.0]);
        assert_eq!(border_for("overflow").widths[0], 5.0);
    }

    #[test]
    fn vertical_align_defaults_and_does_not_inherit() {
        let document = parse(
            "<img id='top' style='vertical-align:top'><span id='child'>text</span><img id='invalid' style='vertical-align:middle'>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        assert_eq!(style_for("top").vertical_align, VerticalAlign::Top);
        assert_eq!(style_for("child").vertical_align, VerticalAlign::Baseline);
        assert_eq!(style_for("invalid").vertical_align, VerticalAlign::Baseline);
    }

    #[test]
    fn line_height_inherits_numbers_as_multipliers_and_lengths_as_pixels() {
        let document = parse(
            "<style>body { line-height: 1.5; } span { font-size: 20px; } #fixed { line-height: 24px; }</style><span>scaled</span><i id='fixed'>fixed</i>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let span = document
            .node_ids()
            .find(|&id| {
                matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "span")
            })
            .unwrap();
        let fixed = document
            .node_ids()
            .find(|&id| {
                matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "fixed"))
            })
            .unwrap();

        assert_eq!(styles.get(span).font_size, 20.0);
        assert_eq!(styles.get(span).line_height, LineHeight::Number(1.5));
        assert_eq!(styles.get(fixed).line_height, LineHeight::Length(24.0));
    }

    #[test]
    fn relative_line_heights_resolve_after_font_size_and_inherit_as_lengths() {
        let document = parse(
            "<div id='percent-first' style='line-height:150%;font-size:20px'></div><div id='em-first' style='line-height:1.5EM;font-size:20px'></div><div id='em-last' style='font-size:20px;line-height:1.5em'></div><div id='percent-parent' style='font-size:20px;line-height:150%'><span id='length-child' style='font-size:40px'></span></div><div id='number-parent' style='font-size:20px;line-height:1.5'><span id='number-child' style='font-size:40px'></span></div><div id='ordered' style='font-size:20px;line-height:1.5em;line-height:24px'></div><div id='important' style='line-height:3'></div><div id='inline-important' style='line-height:3 !important'></div><div id='overflow' style='font-size:3e38px;line-height:17px;line-height:2em'></div><div id='overflow-inherited' style='font-size:20px;line-height:16px'><span id='overflow-child' style='font-size:3e38px;line-height:2em'></span></div><style>#important, #inline-important { font-size:20px; line-height:2em !important; line-height:24px; }</style>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        assert_eq!(
            style_for("percent-first").line_height,
            LineHeight::Length(30.0)
        );
        assert_eq!(style_for("em-first").line_height, LineHeight::Length(30.0));
        assert_eq!(style_for("em-last").line_height, LineHeight::Length(30.0));
        assert_eq!(
            style_for("length-child").line_height,
            LineHeight::Length(30.0)
        );
        assert_eq!(
            style_for("number-child").line_height,
            LineHeight::Number(1.5)
        );
        assert_eq!(style_for("ordered").line_height, LineHeight::Length(24.0));
        assert_eq!(style_for("important").line_height, LineHeight::Length(40.0));
        assert_eq!(
            style_for("inline-important").line_height,
            LineHeight::Number(3.0)
        );
        assert_eq!(style_for("overflow").line_height, LineHeight::Length(17.0));
        assert_eq!(
            style_for("overflow-child").line_height,
            LineHeight::Length(16.0)
        );
    }

    #[test]
    fn root_relative_line_heights_use_the_computed_root_font_size() {
        let document = parse(
            "<html id='root' style='font-size:20px;line-height:1.5rem'><body><div id='before' style='line-height:1.5REM;font-size:10px'></div><div id='after' style='font-size:10px;line-height:2rem'></div><div id='overflow' style='line-height:17px;line-height:2e38rem'></div><style>#important { line-height:1.5rem !important; line-height:24px; }</style><div id='important' style='font-size:10px;line-height:18px'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        assert_eq!(style_for("root").line_height, LineHeight::Length(30.0));
        assert_eq!(style_for("before").line_height, LineHeight::Length(30.0));
        assert_eq!(style_for("after").line_height, LineHeight::Length(40.0));
        assert_eq!(style_for("overflow").line_height, LineHeight::Length(17.0));
        assert_eq!(style_for("important").line_height, LineHeight::Length(30.0));
    }

    #[test]
    fn relative_line_height_calculations_resolve_after_font_size_and_keep_fallback() {
        let document = parse(
            "<html id='root' style='font-size:20px;line-height:calc(1rem + 10px)'><body><div id='em-first' style='line-height:calc(1em + 2px);font-size:10px'></div><div id='mixed' style='font-size:20px;line-height:calc(50% + 1rem)'></div><div id='rem-first' style='line-height:calc(2rem - 0.5em);font-size:30px'></div><div id='negative' style='line-height:17px;line-height:calc(1rem - 30px)'></div><div id='overflow' style='line-height:18px;line-height:calc(2e38rem + 1e38rem)'></div><style>#important { line-height:calc(0.5rem + 20px) !important; line-height:24px; }</style><div id='important' style='font-size:10px;line-height:18px'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        assert_eq!(style_for("root").line_height, LineHeight::Length(30.0));
        assert_eq!(style_for("em-first").line_height, LineHeight::Length(12.0));
        assert_eq!(style_for("mixed").line_height, LineHeight::Length(30.0));
        assert_eq!(style_for("rem-first").line_height, LineHeight::Length(25.0));
        assert_eq!(style_for("negative").line_height, LineHeight::Length(17.0));
        assert_eq!(style_for("overflow").line_height, LineHeight::Length(18.0));
        assert_eq!(style_for("important").line_height, LineHeight::Length(30.0));
    }

    #[test]
    fn line_height_css_wide_values_follow_inheritance_initial_and_cascade() {
        let document = parse(
            "<style>#sheet-important { line-height: inherit !important; }</style><div id='length-parent' style='font-size:20px;line-height:150%'><span id='inherit' style='font-size:40px;line-height:inherit'></span><span id='unset' style='font-size:40px;line-height:unset'></span><span id='initial' style='line-height:initial'></span><span id='initial-after' style='line-height:inherit;line-height:INITIAL'></span><span id='inherit-after' style='line-height:initial;line-height:inherit'></span><span id='inline-important' style='line-height:inherit !important;line-height:initial'></span><span id='sheet-important' style='line-height:initial'></span><span id='unsupported' style='line-height:inherit 2;line-height:revert'></span></div><div id='number-parent' style='font-size:20px;line-height:1.5'><span id='number-unset' style='font-size:40px;line-height:unset'></span></div><div id='root-inherit' style='line-height:inherit'></div><div id='root-unset' style='line-height:unset'></div><div id='root-initial' style='line-height:initial'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        for id in [
            "inherit",
            "unset",
            "inherit-after",
            "inline-important",
            "sheet-important",
            "unsupported",
        ] {
            assert_eq!(style_for(id).line_height, LineHeight::Length(30.0), "{id}");
        }
        assert_eq!(
            style_for("number-unset").line_height,
            LineHeight::Number(1.5)
        );
        for id in [
            "initial",
            "initial-after",
            "root-inherit",
            "root-unset",
            "root-initial",
        ] {
            assert_eq!(style_for(id).line_height, LineHeight::Normal, "{id}");
        }
    }

    #[test]
    fn invalid_length_declarations_do_not_override_valid_computed_values() {
        let document = parse(
            "<style>div { width: 40px; height: 20px; margin-left: 2px; padding: 1px; } div { width: 10; height: -1px; margin-left: 7; padding: 1px 2px 3; }</style><div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let div = document
            .node_ids()
            .find(|&id| {
                matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if &*element.tag_name == "div")
            })
            .unwrap();
        let style = styles.get(div);

        assert_eq!(style.width, Some(LengthPercentage::Length(40.0)));
        assert_eq!(style.height, Some(20.0));
        assert_eq!(style.margin_left, 2.0);
        assert_eq!(style.padding_top, 1.0);
        assert_eq!(style.padding_right, 1.0);
        assert_eq!(style.padding_bottom, 1.0);
        assert_eq!(style.padding_left, 1.0);
    }

    #[test]
    fn border_radii_cascade_per_corner_without_inheriting() {
        let document = parse(
            "<style>div { border-radius: 1px 2px 3px 4px; } #target { border-top-left-radius: 5px 10%; } div { border-radius: 6px 7px; border-top-right-radius: 8px 9% !important; }</style><div id='target' style='border-bottom-left-radius: 9% 2px'><span id='child' style='border-bottom-right-radius: 10px'></span></div><section id='invalid' style='border-radius: 50% / 10% 20% 30% 40% 50%'></section>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        assert_eq!(
            style_for("target").border_radii,
            [
                RadiusPair::new(
                    LengthPercentage::Length(5.0),
                    LengthPercentage::Percentage(10.0)
                ),
                RadiusPair::new(
                    LengthPercentage::Length(8.0),
                    LengthPercentage::Percentage(9.0)
                ),
                RadiusPair::new(LengthPercentage::Length(6.0), LengthPercentage::Length(6.0)),
                RadiusPair::new(
                    LengthPercentage::Percentage(9.0),
                    LengthPercentage::Length(2.0)
                ),
            ]
        );
        assert_eq!(
            style_for("child").border_radii[2],
            RadiusPair::new(
                LengthPercentage::Length(10.0),
                LengthPercentage::Length(10.0)
            )
        );
        assert_eq!(style_for("invalid").border_radii, [RadiusPair::ZERO; 4]);
    }

    #[test]
    fn font_relative_border_radii_use_final_element_and_root_font_sizes() {
        let document = parse(
            "<html id='root' style='font-size:20px;border-radius:2em 1rem'><body><div id='before' style='border-radius:1em 2rem / 3rem 4em;font-size:10px'></div><div id='after' style='font-size:30px;border-radius:1em 2rem / 3rem 4em'></div><div id='longhands' style='font-size:10px;border-top-left-radius:2em 1rem;border-top-right-radius:3rem 4em;border-bottom-right-radius:5em;border-bottom-left-radius:6rem 7em'></div><div id='mixed' style='font-size:10px;border-radius:10% 2em / 20% 3rem'></div><div id='important' style='font-size:10px;border-radius:2em !important;border-radius:3em'></div><div id='important-after' style='font-size:10px;border-radius:2em;border-radius:3em !important'></div><div id='overflow' style='font-size:3e38px;border-radius:5px;border-radius:2em'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let radii_for = |target: &str| styles.get(node_with_id(&document, target)).border_radii;

        assert_eq!(
            radii_for("root"),
            [
                RadiusPair::new(
                    LengthPercentage::Length(40.0),
                    LengthPercentage::Length(40.0)
                ),
                RadiusPair::new(
                    LengthPercentage::Length(20.0),
                    LengthPercentage::Length(20.0)
                ),
                RadiusPair::new(
                    LengthPercentage::Length(40.0),
                    LengthPercentage::Length(40.0)
                ),
                RadiusPair::new(
                    LengthPercentage::Length(20.0),
                    LengthPercentage::Length(20.0)
                ),
            ]
        );
        assert_eq!(
            radii_for("before"),
            [
                RadiusPair::new(
                    LengthPercentage::Length(10.0),
                    LengthPercentage::Length(60.0)
                ),
                RadiusPair::new(
                    LengthPercentage::Length(40.0),
                    LengthPercentage::Length(40.0)
                ),
                RadiusPair::new(
                    LengthPercentage::Length(10.0),
                    LengthPercentage::Length(60.0)
                ),
                RadiusPair::new(
                    LengthPercentage::Length(40.0),
                    LengthPercentage::Length(40.0)
                ),
            ]
        );
        assert_eq!(
            radii_for("after"),
            [
                RadiusPair::new(
                    LengthPercentage::Length(30.0),
                    LengthPercentage::Length(60.0)
                ),
                RadiusPair::new(
                    LengthPercentage::Length(40.0),
                    LengthPercentage::Length(120.0)
                ),
                RadiusPair::new(
                    LengthPercentage::Length(30.0),
                    LengthPercentage::Length(60.0)
                ),
                RadiusPair::new(
                    LengthPercentage::Length(40.0),
                    LengthPercentage::Length(120.0)
                ),
            ]
        );
        assert_eq!(
            radii_for("longhands"),
            [
                RadiusPair::new(
                    LengthPercentage::Length(20.0),
                    LengthPercentage::Length(20.0)
                ),
                RadiusPair::new(
                    LengthPercentage::Length(60.0),
                    LengthPercentage::Length(40.0)
                ),
                RadiusPair::new(
                    LengthPercentage::Length(50.0),
                    LengthPercentage::Length(50.0)
                ),
                RadiusPair::new(
                    LengthPercentage::Length(120.0),
                    LengthPercentage::Length(70.0)
                ),
            ]
        );
        assert_eq!(
            radii_for("mixed")[0],
            RadiusPair::new(
                LengthPercentage::Percentage(10.0),
                LengthPercentage::Percentage(20.0)
            )
        );
        assert_eq!(
            radii_for("mixed")[1].horizontal,
            LengthPercentage::Length(20.0)
        );
        assert_eq!(
            radii_for("mixed")[1].vertical,
            LengthPercentage::Length(60.0)
        );
        assert_eq!(
            radii_for("important"),
            [RadiusPair::new(
                LengthPercentage::Length(20.0),
                LengthPercentage::Length(20.0)
            ); 4]
        );
        assert_eq!(
            radii_for("important-after"),
            [RadiusPair::new(
                LengthPercentage::Length(30.0),
                LengthPercentage::Length(30.0)
            ); 4]
        );
        assert_eq!(
            radii_for("overflow"),
            [RadiusPair::new(LengthPercentage::Length(5.0), LengthPercentage::Length(5.0)); 4]
        );
    }

    #[test]
    fn relative_border_radius_calculations_use_final_font_bases_and_fallback() {
        let document = parse(
            "<style>#calc-important{border-radius:calc(1em + 2px)!important}</style><html style='font-size:20px'><body><div id='before' style='border-radius:calc(1em + 2px) 2rem / calc(1rem + 3px) 4em;font-size:10px'></div><div id='after' style='font-size:30px;border-radius:calc(1em + 2px) calc(2rem + 4px) / calc(2em + 1px) calc(1rem + 3px)'></div><div id='corner' style='font-size:10px;border-top-left-radius:calc(2em + 1px) calc(1rem + 3px)'></div><div id='negative' style='font-size:10px;border-radius:5px;border-radius:calc(1em - 100px)'></div><div id='overflow' style='font-size:3e38px;border-radius:5px;border-radius:calc(2em + 2px)'></div><div id='overflow-shorthand' style='font-size:3e38px;border-radius:5px;border-radius:calc(2em + 2px) calc(1rem + 4px)'></div><div id='corner-negative' style='font-size:10px;border-bottom-right-radius:5px;border-bottom-right-radius:calc(1em - 100px)'></div><div id='corner-overflow' style='font-size:3e38px;border-top-left-radius:5px;border-top-left-radius:calc(2em + 2px) calc(1rem + 4px)'></div><div id='calc-important' style='font-size:10px;border-radius:calc(2em + 4px)'></div><div id='calc-important-after' style='font-size:10px;border-radius:calc(2em + 4px);border-radius:calc(3em + 6px)!important'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let radii_for = |target: &str| styles.get(node_with_id(&document, target)).border_radii;
        let pair = |horizontal, vertical| {
            RadiusPair::new(
                LengthPercentage::Length(horizontal),
                LengthPercentage::Length(vertical),
            )
        };

        assert_eq!(
            radii_for("before"),
            [
                pair(12.0, 23.0),
                pair(40.0, 40.0),
                pair(12.0, 23.0),
                pair(40.0, 40.0)
            ]
        );
        assert_eq!(
            radii_for("after"),
            [
                pair(32.0, 61.0),
                pair(44.0, 23.0),
                pair(32.0, 61.0),
                pair(44.0, 23.0)
            ]
        );
        assert_eq!(radii_for("corner")[0], pair(21.0, 23.0));
        assert_eq!(radii_for("negative"), [pair(5.0, 5.0); 4]);
        assert_eq!(radii_for("overflow"), [pair(5.0, 5.0); 4]);
        assert_eq!(radii_for("overflow-shorthand"), [pair(5.0, 5.0); 4]);
        assert_eq!(radii_for("corner-negative")[2], pair(5.0, 5.0));
        assert_eq!(radii_for("corner-overflow")[0], pair(5.0, 5.0));
        assert_eq!(radii_for("calc-important"), [pair(12.0, 12.0); 4]);
        assert_eq!(radii_for("calc-important-after"), [pair(36.0, 36.0); 4]);
    }

    #[test]
    fn border_radius_initial_and_unset_reset_only_selected_corners_and_follow_cascade() {
        let document = parse(
            "<div id='shorthand-initial' style='border-radius:10px 20px 30px 40px / 5px 6px 7px 8px;border-radius:INITIAL'></div><div id='shorthand-unset' style='border-radius:10px 20px 30px 40px / 5px 6px 7px 8px;border-radius:unset'></div><div id='top-left' style='border-radius:10px 20px 30px 40px / 5px 6px 7px 8px;border-top-left-radius:initial'></div><div id='top-right' style='border-radius:10px 20px 30px 40px / 5px 6px 7px 8px;border-top-right-radius:unset'></div><div id='bottom-right' style='border-radius:10px 20px 30px 40px / 5px 6px 7px 8px;border-bottom-right-radius:initial'></div><div id='bottom-left' style='border-radius:10px 20px 30px 40px / 5px 6px 7px 8px;border-bottom-left-radius:unset'></div><div id='order-before' style='border-radius:initial;border-radius:1px'></div><div id='order-after' style='border-radius:1px;border-radius:unset'></div><div id='important-before' style='border-radius:2px !important;border-radius:initial'></div><div id='important-after' style='border-radius:2px;border-radius:initial !important'></div><div id='parent' style='border-radius:12px'><div id='unset-child' style='border-radius:unset'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let radii_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node).border_radii
        };
        let explicit_radii = [
            RadiusPair::new(
                LengthPercentage::Length(10.0),
                LengthPercentage::Length(5.0),
            ),
            RadiusPair::new(
                LengthPercentage::Length(20.0),
                LengthPercentage::Length(6.0),
            ),
            RadiusPair::new(
                LengthPercentage::Length(30.0),
                LengthPercentage::Length(7.0),
            ),
            RadiusPair::new(
                LengthPercentage::Length(40.0),
                LengthPercentage::Length(8.0),
            ),
        ];

        assert_eq!(radii_for("shorthand-initial"), [RadiusPair::ZERO; 4]);
        assert_eq!(radii_for("shorthand-unset"), [RadiusPair::ZERO; 4]);
        assert_eq!(
            radii_for("top-left"),
            [
                RadiusPair::ZERO,
                explicit_radii[1],
                explicit_radii[2],
                explicit_radii[3]
            ]
        );
        assert_eq!(
            radii_for("top-right"),
            [
                explicit_radii[0],
                RadiusPair::ZERO,
                explicit_radii[2],
                explicit_radii[3]
            ]
        );
        assert_eq!(
            radii_for("bottom-right"),
            [
                explicit_radii[0],
                explicit_radii[1],
                RadiusPair::ZERO,
                explicit_radii[3]
            ]
        );
        assert_eq!(
            radii_for("bottom-left"),
            [
                explicit_radii[0],
                explicit_radii[1],
                explicit_radii[2],
                RadiusPair::ZERO
            ]
        );
        assert_eq!(
            radii_for("order-before"),
            [RadiusPair::new(LengthPercentage::Length(1.0), LengthPercentage::Length(1.0)); 4]
        );
        assert_eq!(radii_for("order-after"), [RadiusPair::ZERO; 4]);
        assert_eq!(
            radii_for("important-before"),
            [RadiusPair::new(LengthPercentage::Length(2.0), LengthPercentage::Length(2.0)); 4]
        );
        assert_eq!(radii_for("important-after"), [RadiusPair::ZERO; 4]);
        assert_eq!(radii_for("unset-child"), [RadiusPair::ZERO; 4]);
    }

    #[test]
    fn border_radius_inherit_copies_parent_computed_pairs_and_follows_cascade() {
        let document = parse(
            "<html id='root' style='border-radius:inherit'><body><div id='parent' style='border-radius:20% 8px 30% 4px / 25% 6px 35% 10px'><div id='all' style='border-radius:2px;border-radius:inherit'></div><div id='top-left' style='border-radius:1px 2px 3px 4px / 5px 6px 7px 8px;border-top-left-radius:inherit'></div><div id='top-right' style='border-radius:1px 2px 3px 4px / 5px 6px 7px 8px;border-top-right-radius:inherit'></div><div id='bottom-right' style='border-radius:1px 2px 3px 4px / 5px 6px 7px 8px;border-bottom-right-radius:inherit'></div><div id='bottom-left' style='border-radius:1px 2px 3px 4px / 5px 6px 7px 8px;border-bottom-left-radius:inherit'></div><div id='order-before' style='border-radius:inherit;border-radius:1px'></div><div id='order-after' style='border-radius:1px;border-radius:inherit'></div><div id='important-before' style='border-radius:2px !important;border-radius:inherit'></div><div id='important-after' style='border-radius:2px;border-radius:inherit !important'></div><div id='corner-important-before' style='border-top-left-radius:3px !important;border-top-left-radius:inherit'></div><div id='corner-important-after' style='border-top-left-radius:3px;border-top-left-radius:inherit !important'></div></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let radii_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node).border_radii
        };
        let parent_radii = [
            RadiusPair::new(
                LengthPercentage::Percentage(20.0),
                LengthPercentage::Percentage(25.0),
            ),
            RadiusPair::new(LengthPercentage::Length(8.0), LengthPercentage::Length(6.0)),
            RadiusPair::new(
                LengthPercentage::Percentage(30.0),
                LengthPercentage::Percentage(35.0),
            ),
            RadiusPair::new(
                LengthPercentage::Length(4.0),
                LengthPercentage::Length(10.0),
            ),
        ];
        let child_radii = [
            RadiusPair::new(LengthPercentage::Length(1.0), LengthPercentage::Length(5.0)),
            RadiusPair::new(LengthPercentage::Length(2.0), LengthPercentage::Length(6.0)),
            RadiusPair::new(LengthPercentage::Length(3.0), LengthPercentage::Length(7.0)),
            RadiusPair::new(LengthPercentage::Length(4.0), LengthPercentage::Length(8.0)),
        ];

        assert_eq!(radii_for("root"), [RadiusPair::ZERO; 4]);
        assert_eq!(radii_for("all"), parent_radii);
        assert_eq!(
            radii_for("top-left"),
            [
                parent_radii[0],
                child_radii[1],
                child_radii[2],
                child_radii[3]
            ]
        );
        assert_eq!(
            radii_for("top-right"),
            [
                child_radii[0],
                parent_radii[1],
                child_radii[2],
                child_radii[3]
            ]
        );
        assert_eq!(
            radii_for("bottom-right"),
            [
                child_radii[0],
                child_radii[1],
                parent_radii[2],
                child_radii[3]
            ]
        );
        assert_eq!(
            radii_for("bottom-left"),
            [
                child_radii[0],
                child_radii[1],
                child_radii[2],
                parent_radii[3]
            ]
        );
        assert_eq!(
            radii_for("order-before"),
            [RadiusPair::new(LengthPercentage::Length(1.0), LengthPercentage::Length(1.0)); 4]
        );
        assert_eq!(radii_for("order-after"), parent_radii);
        assert_eq!(
            radii_for("important-before"),
            [RadiusPair::new(LengthPercentage::Length(2.0), LengthPercentage::Length(2.0)); 4]
        );
        assert_eq!(radii_for("important-after"), parent_radii);
        assert_eq!(
            radii_for("corner-important-before")[0],
            RadiusPair::new(LengthPercentage::Length(3.0), LengthPercentage::Length(3.0))
        );
        assert_eq!(radii_for("corner-important-after")[0], parent_radii[0]);
    }

    #[test]
    fn width_percentages_and_auto_cascade_without_inheriting() {
        let document = parse(
            "<style>#target { width:40px; min-width:10%; max-width:90%; height:20px; }</style><div id='target' style='width:50%; min-width:25%; max-width:75%; height:auto'><span id='child'></span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };
        let target = style_for("target");
        assert_eq!(target.width, Some(LengthPercentage::Percentage(50.0)));
        assert!(!target.width_auto);
        assert_eq!(target.min_width, LengthPercentage::Percentage(25.0));
        assert_eq!(target.max_width, Some(LengthPercentage::Percentage(75.0)));
        assert!(target.height_auto);
        assert_eq!(target.height, None);

        let child = style_for("child");
        assert_eq!(child.width, None);
        assert_eq!(child.min_width, LengthPercentage::Length(0.0));
        assert_eq!(child.max_width, None);
        assert!(!child.width_auto);
    }

    #[test]
    fn percentage_resolution_rejects_out_of_range_f32_results() {
        assert_eq!(
            LengthPercentage::Percentage(25.0).resolve(400.0),
            Some(100.0)
        );
        assert_eq!(
            LengthPercentage::Percentage(f32::MAX).resolve(f32::MAX),
            None
        );
        assert_eq!(
            LengthPercentage::Percentage(-f32::MAX).resolve(f32::MAX),
            None
        );
    }

    #[test]
    fn min_max_constraints_cascade_and_reject_invalid_inline_values() {
        let document = parse(
            "<style>#target { min-width:20px; max-width:80px; min-height:4px; max-height:40px; }</style><div id='target' style='min-width:30px; max-width:none; min-height:-1px; max-height:10px'><span id='child'></span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let target = document
            .node_ids()
            .find(|&id| {
                matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "target"))
            })
            .unwrap();
        let style = styles.get(target);
        let child = document
            .node_ids()
            .find(|&id| {
                matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "child"))
            })
            .unwrap();
        let child_style = styles.get(child);

        assert_eq!(style.min_width, LengthPercentage::Length(30.0));
        assert_eq!(style.max_width, None);
        assert_eq!(style.min_height, 4.0);
        assert_eq!(style.max_height, Some(10.0));
        assert_eq!(child_style.min_width, LengthPercentage::Length(0.0));
        assert_eq!(child_style.max_width, None);
        assert_eq!(child_style.min_height, 0.0);
        assert_eq!(child_style.max_height, None);
    }

    #[test]
    fn text_alignment_inherits_and_inline_declarations_override_rules() {
        let document = parse(
            "<style>#parent { text-align: center; } #right { text-align: right; } #end-parent { text-align: end; } #justify { text-align: justify; } #justify-all { text-align: justify-all; }</style><div id='parent'><div id='child'></div><div id='right' style='text-align:START'></div><div id='end-parent'><div id='end'></div></div><span id='justify'></span></div><div id='justify-all'><span id='justify-all-child'></span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        assert_eq!(style_for("parent").text_align, TextAlign::Center);
        assert_eq!(style_for("child").text_align, TextAlign::Center);
        assert_eq!(style_for("right").text_align, TextAlign::Start);
        assert_eq!(style_for("end").text_align, TextAlign::End);
        assert_eq!(style_for("justify").text_align, TextAlign::Justify);
        assert_eq!(style_for("justify-all").text_align, TextAlign::Justify);
        assert_eq!(
            style_for("justify-all").text_align_last,
            TextAlignLast::Justify
        );
        assert_eq!(
            style_for("justify-all-child").text_align,
            TextAlign::Justify
        );
        assert_eq!(
            style_for("justify-all-child").text_align_last,
            TextAlignLast::Justify
        );
    }

    #[test]
    fn text_align_last_inherits_justification_and_ignores_unsupported_values() {
        let document = parse(
            "<style>#parent { text-align-last: center; } #justify-parent { text-align-last: justify; } #override { text-align-last: RIGHT; } #reset { text-align-last: auto; }</style><div id='parent'><span id='inherited'></span><span id='override'></span><span id='justify' style='text-align-last:justify'></span><span id='reset'></span></div><div id='justify-parent'><span id='justify-inherited'></span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        assert_eq!(style_for("parent").text_align_last, TextAlignLast::Center);
        assert_eq!(
            style_for("inherited").text_align_last,
            TextAlignLast::Center
        );
        assert_eq!(style_for("override").text_align_last, TextAlignLast::Right);
        assert_eq!(style_for("justify").text_align_last, TextAlignLast::Justify);
        assert_eq!(
            style_for("justify-inherited").text_align_last,
            TextAlignLast::Justify
        );
        assert_eq!(style_for("reset").text_align_last, TextAlignLast::Auto);
        assert_eq!(
            ComputedStyle::default().text_align_last,
            TextAlignLast::Auto
        );
    }

    #[test]
    fn text_align_shorthand_resets_last_alignment_in_cascade_order() {
        let document = parse(
            "<style>#parent { text-align-last: center; } #reset { text-align: justify; } #last-before-align { text-align-last: center; text-align: right; } #align-before-last { text-align: right; text-align-last: center; } #last-specific { text-align-last: right; } div { text-align: left; text-align-last: right; } #align-specific { text-align: center; }</style><div id='parent'><span id='inherited'></span><span id='reset'></span><span id='last-before-align'></span><span id='align-before-last'></span></div><div id='last-specific'></div><div id='align-specific'></div><div id='last-before-justify-all' style='text-align-last:center;text-align:justify-all'></div><div id='last-after-justify-all' style='text-align:justify-all;text-align-last:right'></div><div id='align-after-justify-all' style='text-align:justify-all;text-align:left'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        assert_eq!(
            style_for("inherited").text_align_last,
            TextAlignLast::Center
        );
        assert_eq!(style_for("reset").text_align_last, TextAlignLast::Auto);
        assert_eq!(style_for("reset").text_align, TextAlign::Justify);
        assert_eq!(
            style_for("last-before-align").text_align_last,
            TextAlignLast::Auto
        );
        assert_eq!(
            style_for("align-before-last").text_align_last,
            TextAlignLast::Center
        );
        assert_eq!(
            style_for("last-specific").text_align_last,
            TextAlignLast::Right
        );
        assert_eq!(
            style_for("align-specific").text_align_last,
            TextAlignLast::Auto
        );
        assert_eq!(
            style_for("last-before-justify-all").text_align_last,
            TextAlignLast::Justify
        );
        assert_eq!(
            style_for("last-after-justify-all").text_align_last,
            TextAlignLast::Right
        );
        assert_eq!(
            style_for("align-after-justify-all").text_align,
            TextAlign::Left
        );
        assert_eq!(
            style_for("align-after-justify-all").text_align_last,
            TextAlignLast::Auto
        );
    }

    #[test]
    fn text_indent_inherits_lengths_percentages_and_composed_modifiers() {
        let document = parse(
            "<style>#parent { text-indent: 12px each-line hanging; } #percentage { text-indent: 25%; } #percentage-calc { text-indent:calc(25%); } #mixed { font-size:10px; text-indent:calc(10% + 1em); } #overflow-percentage { text-indent:8px; text-indent:calc(4e38% + 1px); } #override { text-indent: -4px; } #invalid { text-indent: calc(1%+ 2em); }</style><div id='parent'><span id='inherited'><b id='deep'>text</b></span><span id='reset' style='text-indent:0'>text</span></div><div id='percentage'><span id='percentage-child'>text</span></div><div id='percentage-calc'>text</div><div id='mixed'><span id='mixed-child' style='font-size:20px'>text</span></div><div id='overflow-percentage'>text</div><div id='override'>text</div><div id='invalid'>text</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        assert_eq!(
            style_for("inherited").text_indent,
            LengthPercentage::Length(12.0)
        );
        assert_eq!(
            style_for("deep").text_indent,
            LengthPercentage::Length(12.0)
        );
        assert_eq!(style_for("parent").text_indent_percentage_component, 0.0);
        assert!(style_for("parent").text_indent_each_line);
        assert!(style_for("inherited").text_indent_each_line);
        assert!(style_for("deep").text_indent_each_line);
        assert!(style_for("parent").text_indent_hanging);
        assert!(style_for("inherited").text_indent_hanging);
        assert!(style_for("deep").text_indent_hanging);
        assert_eq!(
            style_for("reset").text_indent,
            LengthPercentage::Length(0.0)
        );
        assert!(!style_for("reset").text_indent_each_line);
        assert!(!style_for("reset").text_indent_hanging);
        assert_eq!(
            style_for("percentage-child").text_indent,
            LengthPercentage::Percentage(25.0)
        );
        assert_eq!(
            style_for("percentage-child").text_indent_percentage_component,
            0.0
        );
        assert!(!style_for("percentage-child").text_indent_each_line);
        assert!(!style_for("percentage-child").text_indent_hanging);
        assert_eq!(
            style_for("percentage-calc").text_indent,
            LengthPercentage::Percentage(25.0)
        );
        assert_eq!(
            style_for("percentage-calc").text_indent_percentage_component,
            0.0
        );
        assert_eq!(
            style_for("mixed").text_indent,
            LengthPercentage::Length(10.0)
        );
        assert_eq!(style_for("mixed").text_indent_percentage_component, 10.0);
        assert_eq!(style_for("mixed").resolve_text_indent(100.0), Some(20.0));
        assert_eq!(
            style_for("mixed-child").text_indent,
            LengthPercentage::Length(10.0)
        );
        assert_eq!(
            style_for("mixed-child").text_indent_percentage_component,
            10.0
        );
        assert_eq!(
            style_for("mixed-child").resolve_text_indent(200.0),
            Some(30.0)
        );
        assert_eq!(style_for("reset").text_indent_percentage_component, 0.0);
        assert_eq!(
            style_for("override").text_indent,
            LengthPercentage::Length(-4.0)
        );
        assert_eq!(style_for("override").text_indent_percentage_component, 0.0);
        assert_eq!(
            style_for("overflow-percentage").text_indent,
            LengthPercentage::Length(8.0)
        );
        assert_eq!(
            style_for("invalid").text_indent,
            LengthPercentage::Length(0.0)
        );
    }

    #[test]
    fn font_relative_text_indent_resolves_after_font_size_and_inherits_pixels() {
        let document = parse(
            "<html id='root' style='font-size:20px;text-indent:calc(.5rem + 1px)'><head><style>#important{ text-indent:2em !important }</style></head><body><div id='parent' style='font-size:18px;text-indent:1.5em'><span id='inherited' style='font-size:10px'>text</span></div><div id='ordered' style='text-indent:2em;font-size:12px'></div><div id='mixed' style='font-size:10px;text-indent:calc(1em + .5rem)'></div><div id='negative' style='font-size:10px;text-indent:calc(1em - 40px)'></div><div id='rem' style='text-indent:-1rem'></div><div id='percentage' style='text-indent:-25%'></div><div id='overflow' style='text-indent:9px;text-indent:3e38em'></div><div id='important' style='font-size:10px;text-indent:1em'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let indent_for = |id| styles.get(node_with_id(&document, id)).text_indent;

        assert_eq!(indent_for("root"), LengthPercentage::Length(11.0));
        assert_eq!(indent_for("parent"), LengthPercentage::Length(27.0));
        assert_eq!(indent_for("inherited"), LengthPercentage::Length(27.0));
        assert_eq!(indent_for("ordered"), LengthPercentage::Length(24.0));
        assert_eq!(indent_for("mixed"), LengthPercentage::Length(20.0));
        assert_eq!(indent_for("negative"), LengthPercentage::Length(-30.0));
        assert_eq!(indent_for("rem"), LengthPercentage::Length(-20.0));
        assert_eq!(
            indent_for("percentage"),
            LengthPercentage::Percentage(-25.0)
        );
        assert_eq!(indent_for("overflow"), LengthPercentage::Length(9.0));
        assert_eq!(indent_for("important"), LengthPercentage::Length(20.0));
    }

    #[test]
    fn word_spacing_inherits_and_accepts_normal_and_signed_lengths() {
        let document = parse(
            "<style>#parent { word-spacing: 6px; } #override { word-spacing: -4px; } #reset { word-spacing: normal; } #invalid { word-spacing: 2vw; }</style><div id='parent'><span id='inherited'>text</span><b id='deep'>text</b><span id='reset'>text</span><span id='invalid'>text</span></div><div id='override'>text</div><p id='initial'>text</p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        assert_eq!(style_for("parent").word_spacing, 6.0);
        assert_eq!(style_for("inherited").word_spacing, 6.0);
        assert_eq!(style_for("deep").word_spacing, 6.0);
        assert_eq!(style_for("reset").word_spacing, 0.0);
        assert_eq!(style_for("invalid").word_spacing, 6.0);
        assert_eq!(style_for("override").word_spacing, -4.0);
        assert_eq!(style_for("initial").word_spacing, 0.0);
    }

    #[test]
    fn word_spacing_font_relative_values_use_final_font_bases_and_inherit_pixels() {
        let document = parse(
            "<html style='font-size:20px'><head><style>#important { word-spacing:2rem !important }</style></head><body><div id='final' style='font-size:10px;word-spacing:1em;font-size:12px'></div><div id='root-unit' style='font-size:10px;word-spacing:1REM'></div><div id='calc' style='font-size:10px;word-spacing:calc(-1em + .5rem - 2px)'></div><div id='parent' style='font-size:10px;word-spacing:2em'><span id='inherited' style='font-size:30px'></span></div><div id='lower' style='font-size:1px;word-spacing:-4096em'></div><div id='upper' style='font-size:1px;word-spacing:4096em'></div><div id='out-of-range' style='font-size:4097px;word-spacing:3px;word-spacing:1em'></div><div id='overflow' style='font-size:3e38px;word-spacing:3px;word-spacing:2em'></div><div id='important' style='font-size:10px;word-spacing:-3px'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target)).word_spacing;

        assert_eq!(style_for("final"), 12.0);
        assert_eq!(style_for("root-unit"), 20.0);
        assert_eq!(style_for("calc"), -2.0);
        assert_eq!(style_for("parent"), 20.0);
        assert_eq!(style_for("inherited"), 20.0);
        assert_eq!(style_for("lower"), -4096.0);
        assert_eq!(style_for("upper"), 4096.0);
        assert_eq!(style_for("out-of-range"), 3.0);
        assert_eq!(style_for("overflow"), 3.0);
        assert_eq!(style_for("important"), 40.0);
    }

    #[test]
    fn letter_spacing_inherits_and_accepts_normal_and_signed_lengths() {
        let document = parse(
            "<style>#parent { letter-spacing: 6px; } #override { letter-spacing: -4px; } #reset { letter-spacing: normal; } #invalid { letter-spacing: 2vw; }</style><div id='parent'><span id='inherited'>text</span><b id='deep'>text</b><span id='reset'>text</span><span id='invalid'>text</span></div><div id='override'>text</div><p id='initial'>text</p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        assert_eq!(style_for("parent").letter_spacing, 6.0);
        assert_eq!(style_for("inherited").letter_spacing, 6.0);
        assert_eq!(style_for("deep").letter_spacing, 6.0);
        assert_eq!(style_for("reset").letter_spacing, 0.0);
        assert_eq!(style_for("invalid").letter_spacing, 6.0);
        assert_eq!(style_for("override").letter_spacing, -4.0);
        assert_eq!(style_for("initial").letter_spacing, 0.0);
    }

    #[test]
    fn letter_spacing_font_relative_values_use_final_font_bases_and_inherit_pixels() {
        let document = parse(
            "<html id='root' style='font-size:20px;letter-spacing:calc(.5rem + 1px)'><head><style>#important { letter-spacing:2rem !important }</style></head><body><div id='final' style='font-size:10px;letter-spacing:1em;font-size:12px'></div><div id='root-unit' style='font-size:10px;letter-spacing:1REM'></div><div id='calc' style='font-size:10px;letter-spacing:calc(-1em + .5rem - 2px)'></div><div id='parent' style='font-size:10px;letter-spacing:2em'><span id='inherited' style='font-size:30px'></span></div><div id='lower' style='font-size:1px;letter-spacing:-4096em'></div><div id='upper' style='font-size:1px;letter-spacing:4096em'></div><div id='out-of-range' style='font-size:4097px;letter-spacing:3px;letter-spacing:1em'></div><div id='overflow' style='font-size:3e38px;letter-spacing:3px;letter-spacing:2em'></div><div id='important' style='font-size:10px;letter-spacing:-3px'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let spacing_for = |id| styles.get(node_with_id(&document, id)).letter_spacing;

        assert_eq!(spacing_for("root"), 11.0);
        assert_eq!(spacing_for("final"), 12.0);
        assert_eq!(spacing_for("root-unit"), 20.0);
        assert_eq!(spacing_for("calc"), -2.0);
        assert_eq!(spacing_for("parent"), 20.0);
        assert_eq!(spacing_for("inherited"), 20.0);
        assert_eq!(spacing_for("lower"), -4096.0);
        assert_eq!(spacing_for("upper"), 4096.0);
        assert_eq!(spacing_for("out-of-range"), 3.0);
        assert_eq!(spacing_for("overflow"), 3.0);
        assert_eq!(spacing_for("important"), 40.0);
    }

    #[test]
    fn white_space_inherits_and_supported_values_override_ancestors() {
        let document = parse(
            "<style>#outer { white-space: nowrap; } #reset { white-space: normal; }</style><div id='outer'><span id='inherited'>wrapped words</span><span id='reset'><b id='deep'>normal words</b></span><span id='break-spaces' style='white-space: break-spaces'><i id='break-spaces-inherited'>preserved words</i></span><span id='pre-wrap' style='white-space: pre-wrap'><i id='pre-wrap-inherited'>preserved words</i></span><span id='pre' style='white-space: pre'>preserved words</span></div><pre id='default-pre'><span id='default-pre-inherited'>preserved words</span></pre><pre id='reset-pre' style='white-space:normal'><span id='reset-pre-child'>normal words</span></pre><div id='pre-line' style='white-space:pre-line'><span id='pre-line-inherited'>line text</span></div><p id='initial'>normal words</p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target)).white_space;

        assert_eq!(style_for("outer"), WhiteSpace::NoWrap);
        assert_eq!(style_for("inherited"), WhiteSpace::NoWrap);
        assert_eq!(style_for("deep"), WhiteSpace::Normal);
        assert_eq!(style_for("break-spaces"), WhiteSpace::BreakSpaces);
        assert_eq!(style_for("break-spaces-inherited"), WhiteSpace::BreakSpaces);
        assert_eq!(style_for("pre-wrap"), WhiteSpace::PreWrap);
        assert_eq!(style_for("pre-wrap-inherited"), WhiteSpace::PreWrap);
        assert_eq!(style_for("pre"), WhiteSpace::Pre);
        assert_eq!(style_for("default-pre"), WhiteSpace::Pre);
        assert_eq!(style_for("default-pre-inherited"), WhiteSpace::Pre);
        assert_eq!(style_for("reset-pre"), WhiteSpace::Normal);
        assert_eq!(style_for("reset-pre-child"), WhiteSpace::Normal);
        assert_eq!(style_for("pre-line"), WhiteSpace::PreLine);
        assert_eq!(style_for("pre-line-inherited"), WhiteSpace::PreLine);
        assert_eq!(style_for("initial"), WhiteSpace::Normal);
    }

    #[test]
    fn tab_size_inherits_and_author_values_override_ancestors() {
        let document = parse(
            "<div id='outer' style='tab-size:4'><span id='inherited'><i id='length' style='tab-size:2px'>text</i></span><span id='zero' style='tab-size:0'><b id='zero-inherited'>text</b></span><span id='invalid' style='tab-size:2vw'><b id='invalid-inherited'>text</b></span><p id='default'>text</p></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target)).tab_size;

        let number = |value| TabSize::number(value).unwrap();
        let length = |value| TabSize::length(value).unwrap();
        assert_eq!(style_for("outer"), number(4.0));
        assert_eq!(style_for("inherited"), number(4.0));
        assert_eq!(style_for("length"), length(2.0));
        assert_eq!(style_for("zero"), number(0.0));
        assert_eq!(style_for("zero-inherited"), number(0.0));
        assert_eq!(style_for("invalid"), number(4.0));
        assert_eq!(style_for("invalid-inherited"), number(4.0));
        assert_eq!(style_for("default"), number(4.0));
        assert_eq!(ComputedStyle::default().tab_size, number(8.0));
        assert_eq!(std::mem::size_of::<TabSize>(), std::mem::size_of::<f32>());
    }

    #[test]
    fn tab_size_font_relative_values_use_final_font_bases_and_inherit_pixels() {
        let document = parse(
            "<html style='font-size:20px'><head><style>#important { tab-size:2rem !important }</style></head><body><div id='final' style='font-size:10px;tab-size:2em;font-size:12px'></div><div id='root-unit' style='font-size:10px;tab-size:1REM'></div><div id='calc' style='font-size:10px;tab-size:calc(1em + 1rem)'></div><div id='parent' style='font-size:10px;tab-size:2em'><span id='inherited' style='font-size:30px'></span></div><div id='fallback' style='font-size:10px;tab-size:3;tab-size:calc(1em - 100px)'></div><div id='overflow' style='font-size:3e38px;tab-size:3;tab-size:2em'></div><div id='important' style='font-size:10px;tab-size:3'></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target)).tab_size;

        assert_eq!(style_for("final"), TabSize::length(24.0).unwrap());
        assert_eq!(style_for("root-unit"), TabSize::length(20.0).unwrap());
        assert_eq!(style_for("calc"), TabSize::length(30.0).unwrap());
        assert_eq!(style_for("parent"), TabSize::length(20.0).unwrap());
        assert_eq!(style_for("inherited"), TabSize::length(20.0).unwrap());
        assert_eq!(style_for("fallback"), TabSize::number(3.0).unwrap());
        assert_eq!(style_for("overflow"), TabSize::number(3.0).unwrap());
        assert_eq!(style_for("important"), TabSize::length(40.0).unwrap());
    }

    #[test]
    fn tab_size_number_interval_saturates_at_finite_geometry_limit() {
        let interval = TabSize::number(f32::MAX).unwrap().interval(8.0);

        assert_eq!(interval, f32::MAX);
        assert!(interval.is_finite());
        assert!(TabSize::number(2.0).unwrap().interval(f32::NAN).is_nan());
        assert!(
            TabSize::number(2.0)
                .unwrap()
                .interval(f32::INFINITY)
                .is_infinite()
        );
    }

    #[test]
    fn overflow_wrap_inherits_and_supported_values_override_ancestors() {
        let document = parse(
            "<div id='outer' style='overflow-wrap:anywhere'><span id='inherited'>unbreakable</span><span id='reset' style='overflow-wrap:normal'><b id='deep'>unbreakable</b></span><span id='break-word' style='overflow-wrap:break-word'><b id='break-word-inherited'>unbreakable</b></span><span id='alias' style='word-wrap:break-word'><b id='alias-inherited'>unbreakable</b></span><span id='unsupported' style='word-wrap:unsupported'>unbreakable</span></div><p id='initial'>unbreakable</p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target)).overflow_wrap;

        assert_eq!(style_for("outer"), OverflowWrap::Anywhere);
        assert_eq!(style_for("inherited"), OverflowWrap::Anywhere);
        assert_eq!(style_for("deep"), OverflowWrap::Normal);
        assert_eq!(style_for("unsupported"), OverflowWrap::Anywhere);
        assert_eq!(style_for("break-word"), OverflowWrap::BreakWord);
        assert_eq!(style_for("break-word-inherited"), OverflowWrap::BreakWord);
        assert_eq!(style_for("alias"), OverflowWrap::BreakWord);
        assert_eq!(style_for("alias-inherited"), OverflowWrap::BreakWord);
        assert_eq!(style_for("initial"), OverflowWrap::Normal);
    }

    #[test]
    fn word_break_inherits_supported_values_and_ignores_unsupported_values() {
        let document = parse(
            "<div id='outer' style='word-break:BREAK-ALL'><span id='inherited'>letters</span><span id='reset' style='word-break:normal'><b id='deep'>letters</b></span><span id='keep-all' style='word-break:KEEP-ALL'><b id='keep-all-inherited'>letters</b></span><span id='unsupported' style='word-break:unsupported'>letters</span></div><p id='initial'>letters</p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target)).word_break;

        assert_eq!(style_for("outer"), WordBreak::BreakAll);
        assert_eq!(style_for("inherited"), WordBreak::BreakAll);
        assert_eq!(style_for("deep"), WordBreak::Normal);
        assert_eq!(style_for("keep-all"), WordBreak::KeepAll);
        assert_eq!(style_for("keep-all-inherited"), WordBreak::KeepAll);
        assert_eq!(style_for("unsupported"), WordBreak::BreakAll);
        assert_eq!(style_for("initial"), WordBreak::Normal);
    }

    #[test]
    fn line_break_values_inherit_and_initial_resets_to_auto() {
        let document = parse(
            "<div id='outer' style='line-break:ANYWHERE'><span id='inherited'>a b</span><span id='explicit-inherit' style='line-break:inherit'>a b</span><span id='unset' style='line-break:unset'>a b</span><span id='initial' style='line-break:initial'>a b</span><span id='loose' style='line-break:loose'>a b</span><span id='normal' style='line-break:normal'>a b</span><span id='strict' style='line-break:strict'>a b</span><span id='unsupported' style='line-break:unsupported'>a b</span></div><p id='default'>a b</p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target)).line_break;

        assert_eq!(style_for("outer"), LineBreak::Anywhere);
        assert_eq!(style_for("inherited"), LineBreak::Anywhere);
        assert_eq!(style_for("explicit-inherit"), LineBreak::Anywhere);
        assert_eq!(style_for("unset"), LineBreak::Anywhere);
        assert_eq!(style_for("initial"), LineBreak::Auto);
        assert_eq!(style_for("loose"), LineBreak::Loose);
        assert_eq!(style_for("normal"), LineBreak::Normal);
        assert_eq!(style_for("strict"), LineBreak::Strict);
        assert_eq!(style_for("unsupported"), LineBreak::Anywhere);
        assert_eq!(style_for("default"), LineBreak::Auto);
    }

    #[test]
    fn hyphens_values_inherit_and_initial_resets_to_manual() {
        let document = parse(
            "<div id='outer' style='hyphens:none'><span id='inherited'>a\u{ad}b</span><span id='explicit-inherit' style='hyphens:inherit'>a\u{ad}b</span><span id='unset' style='hyphens:unset'>a\u{ad}b</span><span id='manual' style='hyphens:manual'>a\u{ad}b</span><span id='unsupported' style='hyphens:auto'>a\u{ad}b</span></div><p id='initial' style='hyphens:initial'>a\u{ad}b</p><p id='default'>a\u{ad}b</p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.hyphens(node_with_id(&document, target));

        assert_eq!(style_for("outer"), Hyphens::None);
        assert_eq!(style_for("inherited"), Hyphens::None);
        assert_eq!(style_for("explicit-inherit"), Hyphens::None);
        assert_eq!(style_for("unset"), Hyphens::None);
        assert_eq!(style_for("manual"), Hyphens::Manual);
        assert_eq!(style_for("unsupported"), Hyphens::None);
        assert_eq!(style_for("initial"), Hyphens::Manual);
        assert_eq!(style_for("default"), Hyphens::Manual);

        let memory = styles.memory_stats();
        assert!(memory.hyphens_none_count >= 5);
        assert!(memory.hyphens_none_buffer_capacity_bytes >= std::mem::size_of::<NodeId>());
        assert!(memory.accounted_bytes() >= memory.hyphens_none_buffer_capacity_bytes);
    }

    #[test]
    fn text_justify_values_inherit_with_sparse_node_overrides() {
        let document = parse(
            "<style>#outer { text-justify: none; } #inter-word { text-justify: inter-word; } #inter-character { text-justify: inter-character; } #distribute { text-justify: distribute; }</style><div id='outer'><span id='inherited'>a b</span><span id='explicit-inherit' style='text-justify:inherit'>a b</span><span id='unset' style='text-justify:unset'>a b</span><span id='auto' style='text-justify:auto'>a b</span><span id='inter-word'>a b</span><span id='initial' style='text-justify:initial'>a b</span><span id='unsupported' style='text-justify:bogus'>a b</span><span id='inter-character'>a b</span><span id='distribute'>a b</span></div><p id='default'>a b</p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.text_justify(node_with_id(&document, target));

        assert_eq!(style_for("outer"), TextJustify::None);
        assert_eq!(style_for("inherited"), TextJustify::None);
        assert_eq!(
            styles.text_justify(
                document
                    .node(node_with_id(&document, "inherited"))
                    .unwrap()
                    .first_child()
                    .unwrap()
            ),
            TextJustify::None
        );
        assert_eq!(style_for("explicit-inherit"), TextJustify::None);
        assert_eq!(style_for("unset"), TextJustify::None);
        assert_eq!(style_for("auto"), TextJustify::Auto);
        assert_eq!(style_for("inter-word"), TextJustify::InterWord);
        assert_eq!(style_for("initial"), TextJustify::Auto);
        assert_eq!(style_for("unsupported"), TextJustify::None);
        assert_eq!(style_for("inter-character"), TextJustify::InterCharacter);
        assert_eq!(style_for("distribute"), TextJustify::InterCharacter);
        assert_eq!(style_for("default"), TextJustify::Auto);

        let memory = styles.memory_stats();
        assert!(memory.text_justify_override_count >= 5);
        assert!(
            memory.text_justify_override_buffer_capacity_bytes
                >= std::mem::size_of::<super::TextJustifyOverride>()
        );
        assert!(memory.accounted_bytes() >= memory.text_justify_override_buffer_capacity_bytes);
    }

    #[test]
    fn relative_offsets_resolve_after_property_cascade_and_static_ignores_them() {
        let document = parse(
            "<style>#both { position: relative; left: 10px; right: 20px; top: 3px; bottom: 9px; } #negative { position: relative; right: 5px; bottom: 7px; } #static { position: static; left: 12px; top: 4px; } #reset { position: relative; left: 10px; position: static; }</style><div id='both' style='left:12px'></div><div id='negative'></div><div id='static'></div><div id='reset'></div><div id='unsupported' style='position:absolute; left:99px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        let both = style_for("both");
        assert_eq!(both.position, Position::Relative);
        assert_eq!(both.relative_offset_x, 12.0);
        assert_eq!(both.relative_offset_y, 3.0);

        let negative = style_for("negative");
        assert_eq!(negative.relative_offset_x, -5.0);
        assert_eq!(negative.relative_offset_y, -7.0);

        for target in ["static", "reset", "unsupported"] {
            let style = style_for(target);
            assert_eq!(style.position, Position::Static);
            assert_eq!(style.relative_offset_x, 0.0);
            assert_eq!(style.relative_offset_y, 0.0);
        }
    }

    #[test]
    fn absolute_position_is_limited_to_definite_blocks_in_supported_containers() {
        let mut html = String::from(
            "<div id='viewport' style='position:absolute;left:6px;top:10px;width:25px;height:30px'></div><div id='outer' style='position:relative'><div id='inner' style='position:absolute;left:2px;top:3px;width:20px;height:10px'></div><div><div id='nested-static' style='position:absolute;left:2px;top:3px;width:20px;height:10px'></div></div></div><div id='auto' style='position:absolute;left:2px;top:3px;height:10px'></div><div id='margined' style='position:absolute;left:2px;top:3px;width:20px;height:10px;margin-left:1px'></div><span id='inline-parent' style='position:relative'><div id='inline-child' style='display:block;position:absolute;left:2px;top:3px;width:20px;height:10px'></div></span>",
        );
        let unsupported_tags = [
            "area", "audio", "button", "canvas", "datalist", "embed", "iframe", "img", "input",
            "math", "meter", "object", "optgroup", "option", "progress", "select", "source", "svg",
            "textarea", "track", "video",
        ];
        for (index, tag_name) in unsupported_tags.iter().enumerate() {
            html.push_str(&format!(
                "<{tag_name} id='unsupported-{index}' style='display:block;position:absolute;left:2px;top:3px;width:20px;height:10px'></{tag_name}>"
            ));
        }
        html.push_str(
            "<table id='table-parent' style='display:block;position:relative'><thead id='unsupported-thead' style='display:block;position:absolute;left:2px;top:3px;width:20px;height:10px'><tr><th>head</th></tr></thead><tbody id='unsupported-tbody' style='display:block;position:absolute;left:2px;top:3px;width:20px;height:10px'><tr><td>body</td></tr></tbody><tfoot id='unsupported-tfoot' style='display:block;position:absolute;left:2px;top:3px;width:20px;height:10px'><tr><td>foot</td></tr></tfoot></table>",
        );
        let document = parse(&html).unwrap();
        let styles = compute_styles(&document);

        assert_eq!(
            styles.get(node_with_id(&document, "viewport")).position,
            Position::Absolute
        );
        assert_eq!(
            styles.get(node_with_id(&document, "inner")).position,
            Position::Absolute
        );
        for id in ["nested-static", "auto", "margined", "inline-child"] {
            assert_eq!(
                styles.get(node_with_id(&document, id)).position,
                Position::Static,
                "{id}"
            );
        }
        for index in 0..unsupported_tags.len() {
            let id = format!("unsupported-{index}");
            assert_eq!(
                styles.get(node_with_id(&document, &id)).position,
                Position::Static,
                "{id}"
            );
        }
        for id in [
            "unsupported-thead",
            "unsupported-tbody",
            "unsupported-tfoot",
        ] {
            assert_eq!(
                styles.get(node_with_id(&document, id)).position,
                Position::Static,
                "{id}"
            );
        }
    }

    #[test]
    fn fixed_position_is_limited_to_direct_root_blocks_with_bounded_subtrees() {
        let document = parse(
            "<div id='fixed-left' style='position:fixed;left:5px;top:7px;width:20px;height:10px'></div><div id='fixed-far' style='position:fixed;inset:auto 3px 4px auto;width:20px;height:10px'></div><div id='fixed-no-width' style='position:fixed;left:1px;top:2px;width:auto;height:10px'></div><div id='fixed-opacity' style='position:fixed;left:1px;top:2px;width:20px;height:10px;opacity:.5'></div><div id='fixed-descendant-opacity' style='position:fixed;left:1px;top:2px;width:20px;height:10px'><div style='opacity:.5'></div></div><div id='fixed-scrollport' style='position:fixed;left:1px;top:2px;width:20px;height:10px'><div style='display:block;overflow:auto'></div></div><div id='fixed-nested-parent' style='position:relative'><div id='fixed-nested' style='position:fixed;left:1px;top:2px;width:20px;height:10px'></div></div><img id='fixed-image' style='position:fixed;left:1px;top:2px;width:20px;height:10px'>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        assert_eq!(style_for("fixed-left").position, Position::Fixed);
        assert_eq!(style_for("fixed-left").relative_offset_x, 5.0);
        assert_eq!(style_for("fixed-left").relative_offset_y, 7.0);
        assert_eq!(style_for("fixed-far").position, Position::Fixed);
        assert_eq!(
            styles.absolute_inset_edges(node_with_id(&document, "fixed-far")),
            AbsoluteInsetEdges {
                right: true,
                bottom: true,
                ..AbsoluteInsetEdges::default()
            }
        );
        for id in [
            "fixed-no-width",
            "fixed-opacity",
            "fixed-descendant-opacity",
            "fixed-scrollport",
            "fixed-nested",
            "fixed-image",
        ] {
            assert_eq!(style_for(id).position, Position::Static, "{id}");
        }
        assert_eq!(styles.memory_stats().absolute_inset_override_count, 1);
    }

    #[test]
    fn fixed_position_falls_back_under_root_opacity_or_scrollports() {
        for root_style in ["opacity:.5", "overflow-y:auto"] {
            let document = parse(&format!(
                "<style>body{{{root_style}}}</style><div id='fixed' style='position:fixed;left:1px;top:2px;width:20px;height:10px'></div>"
            ))
            .unwrap();
            let styles = compute_styles(&document);

            assert_eq!(
                styles.get(node_with_id(&document, "fixed")).position,
                Position::Static,
                "body style {root_style}"
            );
        }
    }

    #[test]
    fn fixed_position_accepts_percentage_insets_without_widening_absolute_or_relative_support() {
        let document = parse(
            "<div id='fixed-left' style='position:fixed;left:10%;top:25%;width:20px;height:10px'></div><div id='fixed-end' style='position:fixed;inset:auto 20% 30% auto;width:20px;height:10px'></div><div id='fixed-logical' style='position:fixed;inset-block:30% 40%;inset-inline:10% 20%;width:20px;height:10px'></div><div id='fixed-cascade' style='position:fixed;left:5px;left:15%;top:2px;width:20px;height:10px'></div><div id='absolute-mixed' style='position:absolute;left:10%;right:4px;top:3px;width:20px;height:10px'></div><div id='absolute-percent' style='position:absolute;left:10%;top:3%;width:20px;height:10px'></div><div id='relative-mixed' style='position:relative;left:10%;right:4px;top:3px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        let fixed_left = node_with_id(&document, "fixed-left");
        assert_eq!(style_for("fixed-left").position, Position::Fixed);
        assert_eq!(style_for("fixed-left").relative_offset_x, 10.0);
        assert_eq!(style_for("fixed-left").relative_offset_y, 25.0);
        assert_eq!(
            styles.absolute_inset_edges(fixed_left),
            AbsoluteInsetEdges {
                horizontal_percentage: true,
                vertical_percentage: true,
                ..AbsoluteInsetEdges::default()
            }
        );

        let fixed_end = node_with_id(&document, "fixed-end");
        assert_eq!(style_for("fixed-end").position, Position::Fixed);
        assert_eq!(style_for("fixed-end").relative_offset_x, 20.0);
        assert_eq!(style_for("fixed-end").relative_offset_y, 30.0);
        assert_eq!(
            styles.absolute_inset_edges(fixed_end),
            AbsoluteInsetEdges {
                right: true,
                bottom: true,
                horizontal_percentage: true,
                vertical_percentage: true,
            }
        );

        assert_eq!(style_for("fixed-logical").position, Position::Fixed);
        assert_eq!(style_for("fixed-logical").relative_offset_x, 10.0);
        assert_eq!(style_for("fixed-logical").relative_offset_y, 30.0);
        assert_eq!(style_for("fixed-cascade").relative_offset_x, 15.0);
        assert!(
            styles
                .absolute_inset_edges(node_with_id(&document, "fixed-cascade"))
                .horizontal_percentage
        );

        assert_eq!(style_for("absolute-mixed").position, Position::Absolute);
        assert_eq!(style_for("absolute-mixed").relative_offset_x, 4.0);
        assert_eq!(
            styles.absolute_inset_edges(node_with_id(&document, "absolute-mixed")),
            AbsoluteInsetEdges {
                right: true,
                ..AbsoluteInsetEdges::default()
            }
        );
        assert_eq!(style_for("absolute-percent").position, Position::Static);
        assert_eq!(style_for("relative-mixed").position, Position::Relative);
        assert_eq!(style_for("relative-mixed").relative_offset_x, -4.0);
        assert_eq!(style_for("relative-mixed").relative_offset_y, 3.0);
        assert_eq!(styles.memory_stats().absolute_inset_override_count, 5);
    }

    #[test]
    fn absolute_position_supports_single_insets_and_requires_definite_bottom_container() {
        let document = parse(
            "<div id='right' style='position:absolute;right:4px;top:3px;width:20px;height:10px'></div><div id='bottom' style='position:absolute;left:5px;bottom:6px;width:20px;height:10px'></div><div id='mixed' style='position:absolute;right:7px;bottom:8px;width:20px;height:10px'></div><div id='both-horizontal' style='position:absolute;left:1px;right:2px;top:3px;width:20px;height:10px'></div><div id='both-vertical' style='position:absolute;left:1px;top:3px;bottom:4px;width:20px;height:10px'></div><div id='both-axes' style='position:absolute;left:2px;right:4px;top:3px;bottom:6px;width:20px;height:10px'></div><div id='auto-bottom-container' style='position:relative'><div id='unsupported-auto-bottom' style='position:absolute;left:1px;bottom:2px;width:20px;height:10px'></div><div id='supported-auto-pair' style='position:absolute;left:1px;top:3px;bottom:4px;width:20px;height:10px'></div></div><div id='fixed-bottom-container' style='position:relative;height:30px'><div id='supported-parent-bottom' style='position:absolute;left:1px;bottom:2px;width:20px;height:10px'></div></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        assert_eq!(style_for("right").position, Position::Absolute);
        assert_eq!(style_for("right").relative_offset_x, 4.0);
        assert_eq!(
            styles.absolute_inset_edges(node_with_id(&document, "right")),
            AbsoluteInsetEdges {
                right: true,
                bottom: false,
                ..AbsoluteInsetEdges::default()
            }
        );
        assert_eq!(style_for("bottom").position, Position::Absolute);
        assert_eq!(style_for("bottom").relative_offset_y, 6.0);
        assert_eq!(
            styles.absolute_inset_edges(node_with_id(&document, "bottom")),
            AbsoluteInsetEdges {
                right: false,
                bottom: true,
                ..AbsoluteInsetEdges::default()
            }
        );
        assert_eq!(style_for("mixed").position, Position::Absolute);
        assert_eq!(
            styles.absolute_inset_edges(node_with_id(&document, "mixed")),
            AbsoluteInsetEdges {
                right: true,
                bottom: true,
                ..AbsoluteInsetEdges::default()
            }
        );
        assert_eq!(
            style_for("supported-parent-bottom").position,
            Position::Absolute
        );

        assert_eq!(style_for("both-horizontal").position, Position::Absolute);
        assert_eq!(style_for("both-horizontal").relative_offset_x, 1.0);
        assert_eq!(
            styles.absolute_inset_edges(node_with_id(&document, "both-horizontal")),
            AbsoluteInsetEdges::default()
        );
        assert_eq!(style_for("both-vertical").position, Position::Absolute);
        assert_eq!(style_for("both-vertical").relative_offset_y, 3.0);
        assert_eq!(
            styles.absolute_inset_edges(node_with_id(&document, "both-vertical")),
            AbsoluteInsetEdges::default()
        );
        assert_eq!(style_for("both-axes").position, Position::Absolute);
        assert_eq!(style_for("both-axes").relative_offset_x, 2.0);
        assert_eq!(style_for("both-axes").relative_offset_y, 3.0);
        assert_eq!(
            styles.absolute_inset_edges(node_with_id(&document, "both-axes")),
            AbsoluteInsetEdges::default()
        );
        assert_eq!(
            style_for("supported-auto-pair").position,
            Position::Absolute
        );
        assert_eq!(style_for("supported-auto-pair").relative_offset_y, 3.0);
        assert_eq!(
            styles.absolute_inset_edges(node_with_id(&document, "supported-auto-pair")),
            AbsoluteInsetEdges::default()
        );

        assert_eq!(
            style_for("unsupported-auto-bottom").position,
            Position::Static
        );
        assert_eq!(
            styles.absolute_inset_edges(node_with_id(&document, "unsupported-auto-bottom")),
            AbsoluteInsetEdges::default()
        );

        let memory = styles.memory_stats();
        assert_eq!(memory.absolute_inset_override_count, 4);
        assert_eq!(
            memory.absolute_inset_override_buffer_capacity_bytes,
            styles.absolute_inset_overrides.capacity()
                * std::mem::size_of::<AbsoluteInsetOverride>()
        );

        let default_document = parse("<div id='plain'></div>").unwrap();
        let default_styles = compute_styles(&default_document);
        assert_eq!(
            default_styles
                .memory_stats()
                .absolute_inset_override_buffer_capacity_bytes,
            0
        );
    }

    #[test]
    fn absolute_position_inset_shorthand_cascades_to_physical_edges() {
        let document = parse(
            "<style>#source-order { position:absolute; inset:1px 2px; top:7px; inset:3px 4px 5px 6px; } #important { position:absolute; inset:2px !important; left:9px; } #important-longhand { position:absolute; inset:2px !important; left:9px !important; }</style><div id='one' style='position:absolute;inset:1px;width:20px;height:10px'></div><div id='two' style='position:absolute;inset:2px 3px;width:20px;height:10px'></div><div id='three' style='position:absolute;inset:1px 2px 3px;width:20px;height:10px'></div><div id='four' style='position:absolute;inset:1px 2px 3px 4px;width:20px;height:10px'></div><div id='right-bottom' style='position:absolute;inset:auto 4px 6px auto;width:20px;height:10px'></div><div id='calc' style='position:absolute;inset:calc(1pc + 12px) auto auto 4px;width:20px;height:10px'></div><div id='source-order' style='width:20px;height:10px'></div><div id='important' style='width:20px;height:10px'></div><div id='important-longhand' style='width:20px;height:10px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        for (id, x, y) in [
            ("one", 1.0, 1.0),
            ("two", 3.0, 2.0),
            ("three", 2.0, 1.0),
            ("four", 4.0, 1.0),
            ("calc", 4.0, 28.0),
            ("source-order", 6.0, 3.0),
            ("important", 2.0, 2.0),
            ("important-longhand", 9.0, 2.0),
        ] {
            let style = style_for(id);
            assert_eq!(style.position, Position::Absolute, "{id}");
            assert_eq!(style.relative_offset_x, x, "{id}");
            assert_eq!(style.relative_offset_y, y, "{id}");
        }
        assert_eq!(
            styles.absolute_inset_edges(node_with_id(&document, "right-bottom")),
            AbsoluteInsetEdges {
                right: true,
                bottom: true,
                ..AbsoluteInsetEdges::default()
            }
        );
        assert_eq!(
            styles.absolute_inset_edges(node_with_id(&document, "calc")),
            AbsoluteInsetEdges::default()
        );
    }

    #[test]
    fn logical_inset_shorthands_follow_the_horizontal_ltr_cascade_mapping() {
        let document = parse(
            "<style>#rule-before { position:relative; inset-inline:1px 2px; left:3px; } #rule-after { position:relative; left:3px; inset-inline:1px 2px; } #important { position:relative; inset-block:2px !important; top:9px; } #important-order { position:relative; inset-block:2px !important; top:9px !important; }</style><div id='block-one' style='position:relative;inset-block:4px'></div><div id='block-pair' style='position:relative;inset-block:3px 6px'></div><div id='block-end' style='position:relative;inset-block:auto 5px'></div><div id='inline-one' style='position:relative;inset-inline:2px'></div><div id='inline-pair' style='position:relative;inset-inline:3px 4px'></div><div id='inline-end' style='position:relative;inset-inline:auto 7px'></div><div id='calc' style='position:relative;inset-inline:calc(1pc + 12px) auto'></div><div id='rule-before'></div><div id='rule-after'></div><div id='important'></div><div id='important-order'></div><div id='absolute-end' style='position:absolute;inset-inline:auto 6px;inset-block:auto 4px;width:20px;height:10px'></div><div id='absolute-pair' style='position:absolute;inset-inline:4px 5px;inset-block:2px 3px;width:20px;height:10px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        for (id, x, y) in [
            ("block-one", 0.0, 4.0),
            ("block-pair", 0.0, 3.0),
            ("block-end", 0.0, -5.0),
            ("inline-one", 2.0, 0.0),
            ("inline-pair", 3.0, 0.0),
            ("inline-end", -7.0, 0.0),
            ("calc", 28.0, 0.0),
            ("rule-before", 3.0, 0.0),
            ("rule-after", 1.0, 0.0),
            ("important", 0.0, 2.0),
            ("important-order", 0.0, 9.0),
        ] {
            let style = style_for(id);
            assert_eq!(style.position, Position::Relative, "{id}");
            assert_eq!(style.relative_offset_x, x, "{id}");
            assert_eq!(style.relative_offset_y, y, "{id}");
        }
        assert_eq!(style_for("absolute-end").position, Position::Absolute);
        assert_eq!(style_for("absolute-pair").position, Position::Absolute);
        assert_eq!(style_for("absolute-end").relative_offset_x, 6.0);
        assert_eq!(style_for("absolute-end").relative_offset_y, 4.0);
        assert_eq!(style_for("absolute-pair").relative_offset_x, 4.0);
        assert_eq!(style_for("absolute-pair").relative_offset_y, 2.0);
        assert_eq!(
            styles.absolute_inset_edges(node_with_id(&document, "absolute-end")),
            AbsoluteInsetEdges {
                right: true,
                bottom: true,
                ..AbsoluteInsetEdges::default()
            }
        );
        assert_eq!(
            styles.absolute_inset_edges(node_with_id(&document, "absolute-pair")),
            AbsoluteInsetEdges::default()
        );
    }

    #[test]
    fn logical_inset_longhands_follow_the_horizontal_ltr_cascade_mapping() {
        let document = parse(
            "<style>#physical-last { position:relative; inset-inline-start:1px; left:3px; inset-block-end:4px; bottom:6px; } #logical-last { position:relative; left:3px; inset-inline-start:1px; bottom:6px; inset-block-end:4px; } #important { position:relative; inset-block-start:2px !important; top:9px; } #important-order { position:relative; inset-inline-end:2px !important; right:9px !important; }</style><div id='physical-last'></div><div id='logical-last'></div><div id='important'></div><div id='important-order'></div><div id='absolute-start' style='position:absolute;inset-inline-start:3px;inset-block-start:2px;width:20px;height:10px'></div><div id='absolute-end' style='position:absolute;inset-inline-end:6px;inset-block-end:4px;width:20px;height:10px'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| styles.get(node_with_id(&document, target));

        for (id, x, y) in [
            ("physical-last", 3.0, -6.0),
            ("logical-last", 1.0, -4.0),
            ("important", 0.0, 2.0),
            ("important-order", -9.0, 0.0),
        ] {
            let style = style_for(id);
            assert_eq!(style.position, Position::Relative, "{id}");
            assert_eq!(style.relative_offset_x, x, "{id}");
            assert_eq!(style.relative_offset_y, y, "{id}");
        }

        let absolute_start = style_for("absolute-start");
        assert_eq!(absolute_start.position, Position::Absolute);
        assert_eq!(absolute_start.relative_offset_x, 3.0);
        assert_eq!(absolute_start.relative_offset_y, 2.0);
        assert_eq!(
            styles.absolute_inset_edges(node_with_id(&document, "absolute-start")),
            AbsoluteInsetEdges::default()
        );

        let absolute_end = style_for("absolute-end");
        assert_eq!(absolute_end.position, Position::Absolute);
        assert_eq!(absolute_end.relative_offset_x, 6.0);
        assert_eq!(absolute_end.relative_offset_y, 4.0);
        assert_eq!(
            styles.absolute_inset_edges(node_with_id(&document, "absolute-end")),
            AbsoluteInsetEdges {
                right: true,
                bottom: true,
                ..AbsoluteInsetEdges::default()
            }
        );
    }

    #[test]
    fn descendant_and_child_selectors_match_dom_ancestry_with_specificity() {
        let document = parse(include_str!(
            "../../../tests/fixtures/selector-combinators.html"
        ))
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        let direct = style_for("direct");
        let deep = style_for("deep");
        let nested = style_for("nested");
        assert_eq!(direct.color, super::Color::rgb(255, 0, 0));
        assert_eq!(direct.font_weight, 700);
        assert_eq!(deep.color, super::Color::rgb(0, 0, 255));
        assert_eq!(deep.font_weight, 400);
        assert_eq!(deep.background, super::Color::rgb(0, 255, 0));
        assert!(deep.italic);
        assert_eq!(nested.background, super::Color::rgb(255, 255, 0));
    }

    #[test]
    fn adjacent_sibling_selectors_ignore_text_and_match_only_the_shared_parent_predecessor() {
        let document = parse(include_str!(
            "../../../tests/fixtures/selector-adjacent.html"
        ))
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        assert_eq!(style_for("rendered").color, super::Color::rgb(0, 128, 0));
        for target in ["not-adjacent", "different-parent", "first-child"] {
            assert_ne!(
                style_for(target).color,
                super::Color::rgb(255, 0, 0),
                "unexpected adjacent-sibling match for {target}"
            );
        }
    }

    #[test]
    fn general_sibling_selectors_match_prior_elements_and_complete_prefix_chains() {
        let document = parse(include_str!(
            "../../../tests/fixtures/selector-general-sibling.html"
        ))
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        let red = super::Color::rgb(255, 0, 0);
        let blue = super::Color::rgb(0, 0, 255);
        let green = super::Color::rgb(0, 128, 0);
        assert_eq!(style_for("rendered").color, red);
        assert_eq!(style_for("continued").color, red);
        assert_eq!(style_for("ancestor-prefix").color, red);
        assert_eq!(style_for("ancestor-prefix").font_weight, 700);
        assert_eq!(style_for("self-prefix").color, blue);
        assert_eq!(style_for("different-parent").color, blue);
        assert_eq!(style_for("before-prefix").background, blue);
        assert_eq!(style_for("after-prefix").background, green);
    }

    #[test]
    fn general_sibling_state_handles_high_fanout_hits_and_misses() {
        let mut html =
            String::from("<style>.marker ~ .target { color: red; }</style><div id='miss'>");
        for index in 0..1_024 {
            html.push_str(&format!("<span class='target' id='miss-{index}'></span>"));
        }
        html.push_str("</div><div id='hit'>");
        html.push_str("<span class='marker'></span>");
        for index in 0..1_024 {
            html.push_str(&format!("<span class='target' id='hit-{index}'></span>"));
        }
        html.push_str("</div>");
        let document = parse(&html).unwrap();
        let styles = compute_styles(&document);
        let color_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node).color
        };

        assert_eq!(color_for("miss-1023"), super::Color::rgb(0, 0, 0));
        assert_eq!(color_for("hit-0"), super::Color::rgb(255, 0, 0));
        assert_eq!(color_for("hit-1023"), super::Color::rgb(255, 0, 0));
    }

    #[test]
    fn general_sibling_matching_survives_selective_rule_index_candidates() {
        let mut html = String::from("<style>.marker ~ .target { color: red; }");
        for index in 0..64 {
            html.push_str(&format!(".unused{index} {{ color: blue; }}"));
        }
        html.push_str("</style><div><span class='marker'></span>");
        for index in 0..1_024 {
            html.push_str(&format!("<span class='target' id='target-{index}'></span>"));
        }
        html.push_str("</div>");
        let document = parse(&html).unwrap();
        let (rules, element_count) = author_styles(&document);
        let index = css::RuleIndex::new(&rules);
        assert!(should_build_author_rule_index(rules.len(), element_count));
        assert!(index.is_selective());
        let target = document
            .node_ids()
            .find(|&id| {
                matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "target-1023"))
            })
            .unwrap();
        let styles = compute_styles(&document);

        assert_eq!(styles.get(target).color, super::Color::rgb(255, 0, 0));
    }

    #[test]
    fn first_child_pseudo_matches_element_order_and_selector_compounds() {
        let document = parse(include_str!(
            "../../../tests/fixtures/selector-first-child.html"
        ))
        .unwrap();
        let styles = compute_styles(&document);
        let html = document
            .children(document.root())
            .find(|&id| {
                matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("html"))
            })
            .unwrap();
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        assert_eq!(styles.get(html).color, super::Color::rgb(128, 0, 128));
        assert_eq!(styles.get(html).background, super::Color::rgb(255, 255, 0));
        assert_eq!(style_for("first").color, super::Color::rgb(0, 128, 0));
        assert_ne!(style_for("not-first").color, super::Color::rgb(255, 0, 0));
        assert_eq!(style_for("nested").background, super::Color::rgb(0, 0, 255));
        assert!(style_for("nested").italic);
        assert_ne!(
            style_for("nested-not-first").background,
            super::Color::rgb(0, 0, 255)
        );
        assert!(!style_for("nested-not-first").italic);
    }

    #[test]
    fn last_child_pseudo_matches_element_order_and_selector_compounds() {
        let document = parse(include_str!(
            "../../../tests/fixtures/selector-last-child.html"
        ))
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        assert_eq!(style_for("last").color, super::Color::rgb(0, 128, 0));
        assert_ne!(
            style_for("nested-not-last").background,
            super::Color::rgb(0, 0, 255)
        );
        assert!(!style_for("nested-not-last").italic);
        assert_ne!(
            style_for("nested-in-non-last-group").background,
            super::Color::rgb(0, 0, 255)
        );
        assert!(style_for("nested-in-non-last-group").italic);
        assert_eq!(
            style_for("nested-last").background,
            super::Color::rgb(0, 0, 255)
        );
        assert!(style_for("nested-last").italic);
    }

    #[test]
    fn nth_child_pseudo_matches_root_siblings_and_ancestor_compounds() {
        let document = parse(include_str!(
            "../../../tests/fixtures/selector-nth-child.html"
        ))
        .unwrap();
        let styles = compute_styles(&document);
        let element_with_id = |target: &str| {
            document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let html = document
            .children(document.root())
            .find(|&id| {
                matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("html"))
            })
            .unwrap();
        let color = super::Color::rgb(0, 128, 0);

        assert_eq!(styles.get(html).background, super::Color::rgb(255, 255, 0));
        assert_eq!(styles.get(element_with_id("one")).color, color);
        assert_eq!(styles.get(element_with_id("two")).font_weight, 700);
        assert_eq!(styles.get(element_with_id("three")).color, color);
        assert_eq!(styles.get(element_with_id("three")).font_weight, 400);
        assert_ne!(styles.get(element_with_id("four")).color, color);
        assert_eq!(
            styles.get(element_with_id("group-two-first")).background,
            super::Color::rgb(0, 0, 255)
        );
        assert_eq!(
            styles.get(element_with_id("group-two-fourth")).background,
            super::Color::rgb(0, 0, 255)
        );
        assert_ne!(
            styles.get(element_with_id("group-one-first")).background,
            super::Color::rgb(0, 0, 255)
        );
    }

    #[test]
    fn nth_last_child_pseudo_matches_root_siblings_and_ancestor_compounds() {
        let document = parse(include_str!(
            "../../../tests/fixtures/selector-nth-last-child.html"
        ))
        .unwrap();
        let styles = compute_styles(&document);
        let element_with_id = |target: &str| {
            document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let html = document
            .children(document.root())
            .find(|&id| {
                matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.tag_name.eq_ignore_ascii_case("html"))
            })
            .unwrap();
        let green = super::Color::rgb(0, 128, 0);

        assert_eq!(styles.get(html).background, super::Color::rgb(255, 255, 0));
        assert_ne!(styles.get(element_with_id("one")).color, green);
        assert_eq!(styles.get(element_with_id("two")).color, green);
        assert_ne!(styles.get(element_with_id("three")).color, green);
        assert_eq!(styles.get(element_with_id("four")).color, green);
        assert_eq!(styles.get(element_with_id("three")).font_weight, 700);
        assert_eq!(styles.get(element_with_id("four")).font_weight, 700);
        assert_eq!(
            styles.get(element_with_id("group-two-target")).background,
            super::Color::rgb(0, 0, 255)
        );
        assert_ne!(
            styles.get(element_with_id("group-one-target")).background,
            super::Color::rgb(0, 0, 255)
        );
        assert_eq!(
            styles.get(element_with_id("both-target")).background,
            super::Color::rgb(128, 0, 128)
        );
    }

    #[test]
    fn of_type_pseudos_match_interleaved_siblings_and_keep_negation_specificity() {
        let document = parse(
            "<style>p { color: blue; } .item:nth-of-type(2) { color: red; } p:nth-last-of-type(2) { font-style: italic; } p:only-of-type { background-color: green; } p:not(:first-of-type) { border-style: solid; }</style><main><span></span><p id='first' class='item'>First</p><em></em><p id='second' class='item'>Second</p><section><p id='only'>Only</p></section></main>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let first = node_with_id(&document, "first");
        let second = node_with_id(&document, "second");
        let only = node_with_id(&document, "only");

        assert_eq!(styles.get(first).color, super::Color::rgb(0, 0, 255));
        assert_eq!(styles.get(second).color, super::Color::rgb(255, 0, 0));
        assert!(styles.get(first).italic);
        assert!(!styles.get(second).italic);
        assert_eq!(
            styles.get(second).border.styles,
            [super::BorderStyle::Solid; 4]
        );
        assert_eq!(styles.get(only).background, super::Color::rgb(0, 128, 0));
    }

    #[test]
    fn empty_pseudo_matches_only_elements_without_element_or_text_content() {
        let document = parse(include_str!("../../../tests/fixtures/selector-empty.html")).unwrap();
        let styles = compute_styles(&document);
        let element_with_id = |target: &str| {
            document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };

        assert_eq!(
            styles.get(element_with_id("empty")).color,
            super::Color::rgb(0, 128, 0)
        );
        assert_eq!(
            styles.get(element_with_id("comment-only")).background,
            super::Color::rgb(255, 255, 0)
        );
        assert_eq!(
            styles.get(element_with_id("whitespace")).color,
            super::Color::rgb(128, 0, 128)
        );
        assert_eq!(
            styles.get(element_with_id("element-child")).color,
            super::Color::rgb(128, 0, 128)
        );
        assert_eq!(
            styles.get(element_with_id("nested-empty")).background,
            super::Color::rgb(0, 0, 255)
        );
        assert_eq!(
            styles.get(element_with_id("descendant")).color,
            super::Color::rgb(128, 0, 128)
        );
        assert_eq!(
            styles.get(element_with_id("specificity")).color,
            super::Color::rgb(0, 0, 255)
        );
        assert_eq!(
            styles.get(element_with_id("invalid-target")).color,
            super::Color::rgb(0, 128, 0)
        );
    }

    #[test]
    fn attribute_selectors_reach_computed_styles_and_invalid_groups_stay_atomic() {
        let document = parse(include_str!(
            "../../../tests/fixtures/selector-attributes.html"
        ))
        .unwrap();
        let styles = compute_styles(&document);
        let element_with_id = |target: &str| {
            document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let target = styles.get(element_with_id("target"));
        assert_eq!(target.color, super::Color::rgb(0, 128, 0));
        assert_eq!(target.font_weight, 700);
        assert!(target.italic);
        assert_eq!(target.background, super::Color::rgb(1, 2, 3));
        assert_eq!(target.border.widths, [2.0; 4]);
        assert_eq!(target.border.colors, [super::Color::rgb(4, 5, 6); 4]);
        assert_eq!(target.font_size, 18.0);
        assert_eq!(target.visibility, super::Visibility::Visible);

        let miss = styles.get(element_with_id("miss"));
        assert_eq!(miss.color, super::Color::BLACK);
        assert_eq!(miss.font_weight, 400);
        assert!(!miss.italic);
        assert_eq!(miss.background, super::Color::TRANSPARENT);
        assert_eq!(miss.font_size, 16.0);
        assert_eq!(miss.visibility, super::Visibility::Visible);

        assert_eq!(
            styles.get(element_with_id("specificity")).color,
            super::Color::rgb(0, 128, 0)
        );
        assert_eq!(
            styles.get(element_with_id("atomic")).color,
            super::Color::rgb(0, 128, 0)
        );
    }

    #[test]
    fn language_pseudo_matches_html_inheritance_and_subtag_boundaries() {
        let document = parse(include_str!(
            "../../../tests/fixtures/selector-language.html"
        ))
        .unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        assert_eq!(style_for("inherited").color, super::Color::rgb(255, 0, 0));
        assert_eq!(style_for("override").color, super::Color::rgb(0, 0, 255));
        assert_eq!(style_for("hyphen").font_weight, 700);
        assert_eq!(style_for("exact").font_weight, 700);
        assert_eq!(style_for("specificity").color, super::Color::rgb(0, 0, 255));
        assert_ne!(style_for("boundary").color, super::Color::rgb(255, 0, 0));
        for target in ["empty", "empty-descendant", "missing", "xml"] {
            assert_ne!(
                style_for(target).color,
                super::Color::rgb(255, 0, 0),
                "unexpected language match for {target}"
            );
        }
        assert_eq!(
            style_for("unknown-code").color,
            super::Color::rgb(255, 165, 0)
        );
        assert_eq!(style_for("not-en").color, super::Color::rgb(0, 128, 0));
        assert_ne!(
            style_for("english-not-en").color,
            super::Color::rgb(128, 0, 128)
        );
    }

    #[test]
    fn line_break_writing_system_follows_bounded_language_and_script_subtags() {
        let mut source = String::from(
            "<main lang='zh'><span id='zh'></span><span id='zh-hans' lang='zh-Hans'></span><span id='zh-latn' lang='zh-Latn'></span><span id='han' lang='ko-Hani'></span><span id='japanese' lang='ja-Jpan'></span><span id='kana' lang='fr-Kana'></span><span id='english' lang='en'></span><span id='empty' lang=''></span><span id='private-use' lang='zh-x-a'></span><span id='extension' lang='ja-u-ca-japanese'></span><span id='private-use-singleton' lang='ja-u-ca-gregory-x-u-nu-latn'></span><span id='incomplete-private-use' lang='zh-x'></span><span id='malformed-private-use' lang='zh-x-!'></span><span id='empty-private-use-subtag' lang='zh-x-'></span><span id='incomplete-extension' lang='ja-u'></span><span id='duplicate-extension-singleton' lang='ja-u-ca-gregory-u-nu-latn'></span><span id='duplicate-extension-case-insensitive' lang='ja-u-ca-gregory-U-nu-latn'></span></main><span id='unknown'></span>",
        );
        source.push_str(&format!(
            "<span id='long' lang='zh-{}'></span>",
            "a".repeat(65)
        ));
        let document = parse(&source).unwrap();
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.has_cjk_line_break_writing_system(node)
        };

        for target in [
            "zh",
            "zh-hans",
            "han",
            "japanese",
            "kana",
            "private-use",
            "extension",
            "private-use-singleton",
        ] {
            assert!(
                style_for(target),
                "missing CJK writing-system context for {target}"
            );
        }
        for target in [
            "zh-latn",
            "english",
            "empty",
            "unknown",
            "long",
            "incomplete-private-use",
            "malformed-private-use",
            "empty-private-use-subtag",
            "incomplete-extension",
            "duplicate-extension-singleton",
            "duplicate-extension-case-insensitive",
        ] {
            assert!(
                !style_for(target),
                "unexpected CJK writing-system context for {target}"
            );
        }
        let memory = styles.memory_stats();
        assert!(memory.cjk_line_break_writing_system_count > 0);
        assert!(
            memory.cjk_line_break_writing_system_buffer_capacity_bytes
                >= memory.cjk_line_break_writing_system_count * std::mem::size_of::<NodeId>()
        );
        assert!(
            memory.accounted_bytes() >= memory.cjk_line_break_writing_system_buffer_capacity_bytes
        );
    }

    #[test]
    fn turkic_case_mapping_follows_inherited_bounded_language_and_latin_script() {
        let mut document = parse(
            "<main id='root' lang='tr' style='text-transform:uppercase'><span id='inherited'>i</span><span id='region' lang='tr-TR'>i</span><span id='az-latin' lang='az-Latn'>i</span><span id='az-default' lang='az-u-ca-gregory'>i</span><span id='tr-cyrillic' lang='tr-Cyrl'>i</span><span id='az-cyrillic' lang='az-Cyrl'>i</span><span id='english' lang='en'>i</span><span id='empty' lang=''>i</span><span id='malformed' lang='tr-x'>i</span><span id='late-script-after-region' lang='tr-TR-Latn'>i</span><span id='late-script-after-variant' lang='tr-rozaj-Latn'>i</span><span id='duplicate-variant' lang='tr-rozaj-ROZAJ'>i</span></main>",
        )
        .unwrap();
        let text_for = |document: &Document, id: &str| {
            document
                .node(node_with_id(document, id))
                .and_then(|node| node.first_child())
                .unwrap()
        };
        let root = node_with_id(&document, "root");
        let inherited_text = text_for(&document, "inherited");
        let region_text = text_for(&document, "region");
        let az_latin_text = text_for(&document, "az-latin");
        let az_default_text = text_for(&document, "az-default");
        let styles = compute_styles(&document);

        for text in [inherited_text, region_text, az_latin_text, az_default_text] {
            assert!(styles.text_transform_for_node(text).1);
        }
        for id in [
            "tr-cyrillic",
            "az-cyrillic",
            "english",
            "empty",
            "malformed",
            "late-script-after-region",
            "late-script-after-variant",
            "duplicate-variant",
        ] {
            assert!(!styles.text_transform_for_node(text_for(&document, id)).1);
        }
        let memory = styles.memory_stats();
        assert_eq!(memory.text_transform_override_count, 4);
        assert_eq!(
            memory.text_transform_override_buffer_capacity_bytes,
            styles.text_transform_overrides.capacity()
                * std::mem::size_of::<super::TextTransformOverride>()
                + styles.turkic_case_mapping_nodes.capacity() * std::mem::size_of::<NodeId>()
        );
        assert!(memory.accounted_bytes() >= memory.text_transform_override_buffer_capacity_bytes);

        document
            .set_element_attribute_value(root, "lang", "en")
            .unwrap();
        let updated = compute_styles(&document);
        assert!(!updated.text_transform_for_node(inherited_text).1);
        assert!(updated.text_transform_for_node(region_text).1);
    }

    #[test]
    fn turkic_lowercase_context_is_indexed_only_for_supported_language_and_script() {
        let document = parse(
            "<main lang='tr' style='text-transform:lowercase'><span id='inherited'>I</span><span id='az-latin' lang='az-Latn'>I</span><span id='english' lang='en'>I</span><span id='tr-cyrillic' lang='tr-Cyrl'>I</span><span id='late-script' lang='tr-TR-Latn'>I</span></main>",
        )
        .unwrap();
        let text_for = |document: &Document, id: &str| {
            document
                .node(node_with_id(document, id))
                .and_then(|node| node.first_child())
                .unwrap()
        };
        let styles = compute_styles(&document);

        assert!(styles.has_turkic_lowercase_text_transform());
        for id in ["inherited", "az-latin"] {
            let node = text_for(&document, id);
            assert!(styles.text_transform_for_node(node).1);
            assert_eq!(
                styles.text_transform_components(node).case(),
                TextTransformCase::Lowercase
            );
        }
        for id in ["english", "tr-cyrillic", "late-script"] {
            assert!(!styles.text_transform_for_node(text_for(&document, id)).1);
        }
    }

    #[test]
    fn indexed_language_selectors_match_class_candidates() {
        let mut source = String::from("<style>.target:lang(en) { color: red; }");
        for index in 0..256 {
            source.push_str(&format!(".unused{index} {{ color: blue; }}"));
        }
        source.push_str("</style><main lang='en'><span class='target' id='indexed'></span>");
        for _ in 0..256 {
            source.push_str("<i></i>");
        }
        source.push_str("</main>");

        let document = parse(&source).unwrap();
        let (rules, element_count) = author_styles(&document);
        assert!(should_build_author_rule_index(rules.len(), element_count));
        assert!(css::RuleIndex::new(&rules).is_selective());
        let styles = compute_styles(&document);
        let target = document
            .node_ids()
            .find(|&id| {
                matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "indexed"))
            })
            .unwrap();
        assert_eq!(styles.get(target).color, super::Color::rgb(255, 0, 0));
    }

    #[test]
    fn indexed_focus_within_selector_matches_ancestor_candidates() {
        let mut source = String::from(
            "<style>#ancestor:focus-within { background-color: red; } #other:not(:focus-within) { color: blue; }",
        );
        for index in 0..256 {
            source.push_str(&format!(".unused{index} {{ color: black; }}"));
        }
        source.push_str("</style><main id='ancestor'><section><span id='target'></span></section></main><p id='other'></p>");
        for _ in 0..256 {
            source.push_str("<i></i>");
        }

        let document = parse(&source).unwrap();
        let (rules, element_count) = author_styles(&document);
        assert!(should_build_author_rule_index(rules.len(), element_count));
        assert!(css::RuleIndex::new(&rules).is_selective());

        let target = node_with_id(&document, "target");
        let ancestor = node_with_id(&document, "ancestor");
        let other = node_with_id(&document, "other");
        let styles = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(target),
                ..StyleInteractionState::default()
            },
        );

        assert_eq!(
            styles.get(ancestor).background,
            super::Color::rgb(255, 0, 0)
        );
        assert_eq!(styles.get(other).color, super::Color::rgb(0, 0, 255));
    }

    #[test]
    fn hover_selectors_match_target_ancestors_and_negation_without_retained_state() {
        let document = parse(
            "<style>#target:hover { color: red; } #ancestor:hover { background-color: blue; } #other:not(:hover) { color: green; }</style><main id='ancestor'><span id='target'>text</span></main><p id='other'></p>",
        )
        .unwrap();
        let target = node_with_id(&document, "target");
        let ancestor = node_with_id(&document, "ancestor");
        let other = node_with_id(&document, "other");
        let text = document
            .node_ids()
            .find(|&id| matches!(document.node(id).map(|node| node.kind()), Some(NodeKind::Text(value)) if value.as_ref() == "text"))
            .unwrap();

        let hovered = compute_styles_with_hover_target(&document, Some(text));
        assert_eq!(hovered.get(target).color, super::Color::rgb(255, 0, 0));
        assert_eq!(
            hovered.get(ancestor).background,
            super::Color::rgb(0, 0, 255)
        );
        assert_eq!(hovered.get(other).color, super::Color::rgb(0, 128, 0));

        let unhovered = compute_styles_with_hover_target(&document, None);
        assert_eq!(unhovered.get(target).color, super::Color::BLACK);
        assert_ne!(
            unhovered.get(ancestor).background,
            super::Color::rgb(0, 0, 255)
        );
        assert_eq!(unhovered.get(other).color, super::Color::rgb(0, 128, 0));
    }

    #[test]
    fn focus_selectors_match_only_the_focused_element_with_class_specificity() {
        let document = parse(
            "<style>#target:focus { color: red; } #target { color: blue; } #ancestor:focus { background-color: blue; } #other:not(:focus) { color: green; }</style><main id='ancestor'><span id='target'>text</span></main><p id='other'></p>",
        )
        .unwrap();
        let target = node_with_id(&document, "target");
        let ancestor = node_with_id(&document, "ancestor");
        let other = node_with_id(&document, "other");

        let focused = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(target),
                ..StyleInteractionState::default()
            },
        );
        assert_eq!(focused.get(target).color, super::Color::rgb(255, 0, 0));
        assert_ne!(
            focused.get(ancestor).background,
            super::Color::rgb(0, 0, 255)
        );
        assert_eq!(focused.get(other).color, super::Color::rgb(0, 128, 0));

        let other_focused = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(other),
                ..StyleInteractionState::default()
            },
        );
        assert_eq!(other_focused.get(other).color, super::Color::BLACK);
    }

    #[test]
    fn focus_visible_matches_only_the_current_focus_target() {
        let document = parse(
            "<style>#target { color: blue; } #target:focus { background-color: yellow; } #target:focus-visible { color: red; } #target:not(:focus-visible) { font-weight: 700; } #ancestor:focus-visible { background-color: green; } #other:focus-visible { font-weight: 700; }</style><main id='ancestor'><span id='target'>text</span></main><button id='other'>other</button>",
        )
        .unwrap();
        let target = node_with_id(&document, "target");
        let ancestor = node_with_id(&document, "ancestor");
        let other = node_with_id(&document, "other");

        let keyboard_focused = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(target),
                focus_visible_target: Some(target),
                ..StyleInteractionState::default()
            },
        );
        assert_eq!(
            keyboard_focused.get(target).color,
            super::Color::rgb(255, 0, 0)
        );
        assert_eq!(
            keyboard_focused.get(target).background,
            super::Color::rgb(255, 255, 0)
        );
        assert_ne!(
            keyboard_focused.get(ancestor).background,
            super::Color::rgb(0, 128, 0)
        );
        assert_eq!(keyboard_focused.get(other).font_weight, 400);

        let pointer_focused = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(target),
                ..StyleInteractionState::default()
            },
        );
        assert_eq!(
            pointer_focused.get(target).color,
            super::Color::rgb(0, 0, 255)
        );
        assert_eq!(
            pointer_focused.get(target).background,
            super::Color::rgb(255, 255, 0)
        );
        assert_eq!(pointer_focused.get(target).font_weight, 700);
        assert_eq!(pointer_focused.get(other).font_weight, 400);

        let mismatched_focus_visible = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(target),
                focus_visible_target: Some(other),
                ..StyleInteractionState::default()
            },
        );
        assert_eq!(
            mismatched_focus_visible.get(target).color,
            super::Color::rgb(0, 0, 255)
        );
        assert_eq!(mismatched_focus_visible.get(target).font_weight, 700);
        assert_eq!(mismatched_focus_visible.get(other).font_weight, 400);
    }

    #[test]
    fn placeholder_shown_styles_follow_live_text_input_values() {
        let mut document = parse(
            "<style>#field:placeholder-shown { color: red; } #field:not(:placeholder-shown) { color: blue; }</style><input id='field' placeholder='Type here'>",
        )
        .unwrap();
        let field = node_with_id(&document, "field");

        assert_eq!(
            compute_styles(&document).get(field).color,
            super::Color::rgb(255, 0, 0)
        );

        document.set_text_input_value(field, "entered").unwrap();
        assert_eq!(
            compute_styles(&document).get(field).color,
            super::Color::rgb(0, 0, 255)
        );

        document.set_text_input_value(field, "").unwrap();
        assert_eq!(
            compute_styles(&document).get(field).color,
            super::Color::rgb(255, 0, 0)
        );

        document
            .remove_element_attribute(field, "placeholder")
            .unwrap();
        assert_eq!(
            compute_styles(&document).get(field).color,
            super::Color::rgb(0, 0, 255)
        );

        document
            .set_element_attribute_value(field, "placeholder", "Type here")
            .unwrap();
        assert_eq!(
            compute_styles(&document).get(field).color,
            super::Color::rgb(255, 0, 0)
        );
    }

    #[test]
    fn textarea_placeholder_selectors_follow_live_value_and_attribute_changes() {
        let mut document = parse(
            "<style>textarea:placeholder-shown { color:red; } textarea:not(:placeholder-shown) { color:blue; } textarea::placeholder { color:#abcdef; }</style><textarea id='field' placeholder='Type here'></textarea>",
        )
        .unwrap();
        let field = node_with_id(&document, "field");

        let styles = compute_styles(&document);
        assert_eq!(styles.get(field).color, Color::rgb(255, 0, 0));
        assert_eq!(
            styles.placeholder_color(field),
            Some(Color::rgb(0xab, 0xcd, 0xef))
        );
        assert_eq!(document.textarea_value_cow(field).as_deref(), Some(""));

        document.set_textarea_value(field, "entered").unwrap();
        assert_eq!(
            compute_styles(&document).get(field).color,
            Color::rgb(0, 0, 255)
        );
        document.set_textarea_value(field, "").unwrap();
        assert_eq!(
            compute_styles(&document).get(field).color,
            Color::rgb(255, 0, 0)
        );

        document
            .remove_element_attribute(field, "placeholder")
            .unwrap();
        let styles = compute_styles(&document);
        assert_eq!(styles.get(field).color, Color::rgb(0, 0, 255));
        assert_eq!(styles.placeholder_color(field), None);

        document
            .set_element_attribute_value(field, "placeholder", "Type here")
            .unwrap();
        let styles = compute_styles(&document);
        assert_eq!(styles.get(field).color, Color::rgb(255, 0, 0));
        assert_eq!(
            styles.placeholder_color(field),
            Some(Color::rgb(0xab, 0xcd, 0xef))
        );
    }

    #[test]
    fn focus_within_matches_the_focused_element_and_its_element_ancestors() {
        let document = parse(
            "<style>#target { color: blue; } #target:focus-within { color: red; } #ancestor:focus-within { background-color: blue; } #container:focus-within { background-color: green; } #target:not(:focus-within) { background-color: green; } #other:not(:focus-within) { font-weight: 700; } #other:focus-within { color: purple; }</style><main id='ancestor'><section id='container'><span id='target'>text</span></section></main><p id='other'></p>",
        )
        .unwrap();
        let target = node_with_id(&document, "target");
        let ancestor = node_with_id(&document, "ancestor");
        let container = node_with_id(&document, "container");
        let other = node_with_id(&document, "other");

        let focused = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(target),
                ..StyleInteractionState::default()
            },
        );
        assert_eq!(focused.get(target).color, super::Color::rgb(255, 0, 0));
        assert_ne!(focused.get(target).background, super::Color::rgb(0, 128, 0));
        assert_eq!(
            focused.get(ancestor).background,
            super::Color::rgb(0, 0, 255)
        );
        assert_eq!(
            focused.get(container).background,
            super::Color::rgb(0, 128, 0)
        );
        assert_eq!(focused.get(other).font_weight, 700);
        assert_ne!(focused.get(other).color, super::Color::rgb(128, 0, 128));

        let unfocused =
            compute_styles_with_interaction_state(&document, StyleInteractionState::default());
        assert_eq!(unfocused.get(target).color, super::Color::rgb(0, 0, 255));
        assert_eq!(
            unfocused.get(target).background,
            super::Color::rgb(0, 128, 0)
        );
        assert_ne!(
            unfocused.get(ancestor).background,
            super::Color::rgb(0, 0, 255)
        );
        assert_ne!(
            unfocused.get(container).background,
            super::Color::rgb(0, 128, 0)
        );
        assert_eq!(unfocused.get(other).font_weight, 700);

        let focus_moved = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                focus_target: Some(other),
                ..StyleInteractionState::default()
            },
        );
        assert_ne!(
            focus_moved.get(ancestor).background,
            super::Color::rgb(0, 0, 255)
        );
        assert_eq!(focus_moved.get(other).color, super::Color::rgb(128, 0, 128));
        assert_ne!(focus_moved.get(other).font_weight, 700);
    }

    #[test]
    fn active_selectors_match_target_and_ancestors_and_support_negation() {
        let document = parse(
            "<style>#target { color: blue; } #target:active { color: red; } #ancestor:active { background-color: blue; } #other:not(:active) { color: green; }</style><main id='ancestor'><span id='target'>text</span></main><p id='other'></p>",
        )
        .unwrap();
        let target = node_with_id(&document, "target");
        let ancestor = node_with_id(&document, "ancestor");
        let other = node_with_id(&document, "other");

        let active = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                active_target: Some(target),
                ..StyleInteractionState::default()
            },
        );
        assert_eq!(active.get(target).color, super::Color::rgb(255, 0, 0));
        assert_eq!(
            active.get(ancestor).background,
            super::Color::rgb(0, 0, 255)
        );
        assert_eq!(active.get(other).color, super::Color::rgb(0, 128, 0));

        let inactive =
            compute_styles_with_interaction_state(&document, StyleInteractionState::default());
        assert_eq!(inactive.get(target).color, super::Color::rgb(0, 0, 255));
    }

    #[test]
    fn target_selectors_match_only_explicit_element_and_support_negation() {
        let document = parse(
            "<style>.target { color: blue; } :target { color: red; } #ancestor:target { background-color: blue; } #target:not(:target) { background-color: red; } #other:not(:target) { background-color: green; }</style><main id='ancestor'><span class='target' id='target'>text</span></main><p id='other'></p>",
        )
        .unwrap();
        let target = node_with_id(&document, "target");
        let ancestor = node_with_id(&document, "ancestor");
        let other = node_with_id(&document, "other");
        let text = document
            .node_ids()
            .find(|&id| matches!(document.node(id).map(|node| node.kind()), Some(NodeKind::Text(value)) if value.as_ref() == "text"))
            .unwrap();

        let selected = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                target_target: Some(target),
                ..StyleInteractionState::default()
            },
        );
        assert_eq!(selected.get(target).color, super::Color::rgb(255, 0, 0));
        assert_ne!(
            selected.get(ancestor).background,
            super::Color::rgb(0, 0, 255)
        );
        assert_eq!(selected.get(other).background, super::Color::rgb(0, 128, 0));
        assert_ne!(
            selected.get(target).background,
            super::Color::rgb(255, 0, 0)
        );

        let unselected =
            compute_styles_with_interaction_state(&document, StyleInteractionState::default());
        assert_eq!(unselected.get(target).color, super::Color::rgb(0, 0, 255));
        assert_eq!(
            unselected.get(target).background,
            super::Color::rgb(255, 0, 0)
        );
        assert_eq!(
            unselected.get(other).background,
            super::Color::rgb(0, 128, 0)
        );

        let text_target = compute_styles_with_interaction_state(
            &document,
            StyleInteractionState {
                target_target: Some(text),
                ..StyleInteractionState::default()
            },
        );
        assert_eq!(text_target.get(target).color, super::Color::rgb(0, 0, 255));
    }

    #[test]
    fn language_attribute_mutations_are_seen_by_the_next_style_pass() {
        let mut document = parse(
            "<style>.target:lang(en) { color: red; }</style><div id='language'><p class='target' id='target'></p></div>",
        )
        .unwrap();
        let node_with_id = |document: &Document, target: &str| {
            document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap()
        };
        let language_node = node_with_id(&document, "language");
        let target_node = node_with_id(&document, "target");
        assert_eq!(
            compute_styles(&document).get(target_node).color,
            super::Color::BLACK
        );

        document
            .set_element_attribute_value(language_node, "lang", "en")
            .unwrap();
        assert_eq!(
            compute_styles(&document).get(target_node).color,
            super::Color::rgb(255, 0, 0)
        );

        document
            .set_element_attribute_value(language_node, "lang", "")
            .unwrap();
        assert_eq!(
            compute_styles(&document).get(target_node).color,
            super::Color::BLACK
        );
    }

    #[test]
    fn computed_style_equality_tracks_placeholder_case_language_context() {
        let mut document =
            parse("<input id='field' lang='tr' placeholder='i' style='text-transform:uppercase'>")
                .unwrap();
        let field = node_with_id(&document, "field");
        let turkish = compute_styles(&document);

        assert!(turkish.text_transform_for_node(field).1);
        document
            .set_element_attribute_value(field, "lang", "en")
            .unwrap();
        let english = compute_styles(&document);

        assert!(!english.text_transform_for_node(field).1);
        assert!(!english.has_same_computed_values(&turkish));
    }

    #[test]
    fn invalid_selector_invalidates_its_entire_selector_group() {
        let document = parse(
            "<style>#target { color: green; } #target, .item:nth-child(n +) { color: red; }</style><div id='target'></div><div class='item'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let target = document
            .node_ids()
            .find(|&id| {
                matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "target"))
            })
            .unwrap();

        assert_eq!(styles.get(target).color, super::Color::rgb(0, 128, 0));
    }

    #[test]
    fn indexed_selector_candidates_still_match_ancestor_adjacent_and_pseudo_selectors() {
        let mut source = String::from(
            "<style>#root .target { color: red; } #root > .target { font-weight: 700; } #root > .previous + .target { font-style: italic; } #indexed-root > .first:first-child { font-style: italic; } #indexed-root > .first:hover { background-color: #00ff00; } #indexed-root > .last:last-child { color: purple; } #indexed-root > .nth:nth-child(2n + 1) { color: red; } #indexed-root > .last:nth-last-child(odd) { font-size: 21px; } #indexed-root > .empty:empty { font-size: 22px; } #indexed-root > [data-indexed=active] { background-color: red; } #placeholder-root > .placeholder::placeholder { color: #123456; }",
        );
        for index in 0..256 {
            source.push_str(&format!(".unused{index} {{ color: #000000; }}"));
        }
        source.push_str("</style><div id='root'><section><span id='deep' class='target'></span></section><span class='previous'></span><span id='direct' class='target'></span>");
        for _ in 0..256 {
            source.push_str("<i></i>");
        }
        source.push_str("</div><div id='indexed-root'><span id='indexed-first' class='first nth'></span><span id='indexed-second' class='first nth'></span><span id='indexed-empty' class='empty'></span><span id='indexed-nonempty' class='empty'>x</span><span id='indexed-attribute' data-indexed='active'></span><span id='indexed-penultimate' class='last'></span><span id='indexed-last' class='last'></span></div><div id='placeholder-root'><input id='indexed-placeholder' class='placeholder' placeholder='hint'></div>");

        let document = parse(&source).unwrap();
        let (rules, element_count) = author_styles(&document);
        assert!(should_build_author_rule_index(rules.len(), element_count));
        assert!(css::RuleIndex::new(&rules).is_selective());
        let styles = compute_styles(&document);
        let style_for = |target: &str| {
            let node = document
                .node_ids()
                .find(|&id| {
                    matches!(document.node(id).map(|node| node.kind()),
                        Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == target))
                })
                .unwrap();
            styles.get(node)
        };

        assert_eq!(style_for("deep").color, super::Color::rgb(255, 0, 0));
        assert_eq!(style_for("deep").font_weight, 400);
        assert!(!style_for("deep").italic);
        assert_eq!(style_for("direct").font_weight, 700);
        assert!(style_for("direct").italic);
        assert!(style_for("indexed-first").italic);
        assert!(!style_for("indexed-second").italic);
        assert_eq!(
            style_for("indexed-first").color,
            super::Color::rgb(255, 0, 0)
        );
        assert_ne!(
            style_for("indexed-second").color,
            super::Color::rgb(255, 0, 0)
        );
        assert_ne!(
            style_for("indexed-penultimate").color,
            super::Color::rgb(128, 0, 128)
        );
        assert_eq!(
            style_for("indexed-last").color,
            super::Color::rgb(128, 0, 128)
        );
        assert_eq!(style_for("indexed-last").font_size, 21.0);
        assert_ne!(style_for("indexed-penultimate").font_size, 21.0);
        assert_eq!(style_for("indexed-empty").font_size, 22.0);
        assert_ne!(style_for("indexed-nonempty").font_size, 22.0);
        assert_eq!(
            style_for("indexed-attribute").background,
            super::Color::rgb(255, 0, 0)
        );
        let placeholder = document
            .node_ids()
            .find(|&id| {
                matches!(document.node(id).map(|node| node.kind()),
                    Some(NodeKind::Element(element)) if element.attributes.iter().any(|attribute| &*attribute.name == "id" && &*attribute.value == "indexed-placeholder"))
            })
            .unwrap();
        assert_eq!(
            styles.placeholder_color(placeholder),
            Some(super::Color::rgb(0x12, 0x34, 0x56))
        );

        let hovered_styles = compute_styles_with_hover_target(
            &document,
            Some(node_with_id(&document, "indexed-first")),
        );
        assert_eq!(
            hovered_styles
                .get(node_with_id(&document, "indexed-first"))
                .background,
            super::Color::rgb(0, 255, 0)
        );
        assert_ne!(
            hovered_styles
                .get(node_with_id(&document, "indexed-second"))
                .background,
            super::Color::rgb(0, 255, 0)
        );
    }

    #[test]
    fn large_author_rule_corpus_preserves_selector_and_cascade_results() {
        const RULE_COUNT: usize = 128;
        const ELEMENT_COUNT: usize = 1_024;

        let mut source = String::from("<style>");
        for bucket in 0..RULE_COUNT {
            source.push_str(&format!(".bucket{bucket} {{ color: #{bucket:06x}; }}"));
        }
        source.push_str(
            ".bucket37 { color: #010203 !important; } #winner { color: #aabbcc !important; } div { font-size: 15px; } * { background-color: #012345; }",
        );
        source.push_str("</style>");
        for index in 0..ELEMENT_COUNT {
            if index + 1 == ELEMENT_COUNT {
                source.push_str(&format!(
                    "<div id='winner' class='bucket{}'></div>",
                    index % RULE_COUNT
                ));
            } else {
                source.push_str(&format!("<div class='bucket{}'></div>", index % RULE_COUNT));
            }
        }

        let document = parse(&source).unwrap();
        let (author_rules, element_count) = super::author_styles(&document);
        assert!(super::should_build_author_rule_index(
            author_rules.len(),
            element_count
        ));
        let general_sibling_prefix_index = css::GeneralSiblingPrefixIndex::new(&author_rules);
        let scanning_styles = super::compute_styles_with_resolver(
            &document,
            super::ScanningAuthorStyleResolver(&author_rules),
            StyleInteractionState::default(),
            None,
            &general_sibling_prefix_index,
        );
        let index = css::RuleIndex::new(&author_rules);
        assert!(index.is_selective());
        let indexed_styles = super::compute_styles_with_resolver(
            &document,
            super::IndexedAuthorStyleResolver {
                rules: &author_rules,
                index,
                candidate_rule_ids: Vec::new(),
            },
            StyleInteractionState::default(),
            None,
            &general_sibling_prefix_index,
        );
        let styles = compute_styles(&document);
        assert_eq!(styles, scanning_styles);
        assert_eq!(styles, indexed_styles);
        let mut seen = 0;
        for id in document.node_ids() {
            let Some(node) = document.node(id) else {
                continue;
            };
            let NodeKind::Element(element) = node.kind() else {
                continue;
            };
            if &*element.tag_name != "div" {
                continue;
            }
            let class = element
                .attributes
                .iter()
                .find(|attribute| &*attribute.name == "class")
                .unwrap()
                .value
                .as_ref();
            let bucket = class
                .strip_prefix("bucket")
                .unwrap()
                .parse::<usize>()
                .unwrap();
            let is_winner = element
                .attributes
                .iter()
                .any(|attribute| &*attribute.name == "id" && &*attribute.value == "winner");
            let expected_color = if is_winner {
                super::Color::rgb(0xaa, 0xbb, 0xcc)
            } else if bucket == 37 {
                super::Color::rgb(1, 2, 3)
            } else {
                super::Color::rgb(0, 0, bucket as u8)
            };
            let style = styles.get(id);
            assert_eq!(style.color, expected_color);
            assert_eq!(style.background, super::Color::rgb(1, 35, 69));
            assert_eq!(style.font_size, 15.0);
            seen += 1;
        }

        assert_eq!(seen, ELEMENT_COUNT);
    }

    #[test]
    fn text_nodes_do_not_justify_a_style_index_for_a_small_element_tree() {
        const RULE_COUNT: usize = 512;
        const TEXT_NODE_COUNT: usize = 256;

        let mut document = Document::new();
        let html = document.create_element("html", Vec::new()).unwrap();
        document.append_child(document.root(), html).unwrap();
        let head = document.create_element("head", Vec::new()).unwrap();
        document.append_child(html, head).unwrap();
        let style = document.create_element("style", Vec::new()).unwrap();
        document.append_child(head, style).unwrap();
        let mut stylesheet = String::new();
        for rule in 0..RULE_COUNT {
            if rule == 0 {
                stylesheet.push_str(".target { color: #123456; }");
            } else {
                stylesheet.push_str(&format!(".unused{rule} {{ color: red; }}"));
            }
        }
        let stylesheet_text = document.create_text(stylesheet.into_boxed_str()).unwrap();
        document.append_child(style, stylesheet_text).unwrap();
        let body = document.create_element("body", Vec::new()).unwrap();
        document.append_child(html, body).unwrap();
        let target = document
            .create_element("div", vec![Attribute::new("class", "target")])
            .unwrap();
        document.append_child(body, target).unwrap();
        for _ in 0..TEXT_NODE_COUNT {
            let text = document.create_text("x").unwrap();
            document.append_child(body, text).unwrap();
        }

        let (rules, element_count) = super::author_styles(&document);
        assert_eq!(element_count, 5);
        assert!(rules.len() * document.len() >= super::MIN_AUTHOR_SELECTOR_CHECKS_FOR_INDEX);
        assert!(!super::should_build_author_rule_index(
            rules.len(),
            element_count
        ));

        let styles = compute_styles(&document);
        assert_eq!(
            styles.get(target).color,
            super::Color::rgb(0x12, 0x34, 0x56)
        );
    }

    #[test]
    fn author_styles_control_display_and_block_box_values() {
        let document = parse(
            "<style>.hidden { display: none; } .box { display: block; width: 60px; height: 40px; margin: 4px 5px 6px 7px; padding: 6px 8px; }</style><div class='hidden'>gone</div><div class='box'>shown</div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let mut hidden = None;
        let mut visible = None;
        for id in document.node_ids() {
            let Some(node) = document.node(id) else {
                continue;
            };
            if let NodeKind::Element(element) = node.kind() {
                match element.tag_name.as_ref() {
                    "div" if element.attributes.iter().any(|a| &*a.value == "hidden") => {
                        hidden = Some(id)
                    }
                    "div" if element.attributes.iter().any(|a| &*a.value == "box") => {
                        visible = Some(id)
                    }
                    _ => {}
                }
            }
        }

        assert_eq!(styles.get(hidden.unwrap()).display, Display::None);
        let style = styles.get(visible.unwrap());
        assert_eq!(style.width, Some(LengthPercentage::Length(60.0)));
        assert_eq!(style.height, Some(40.0));
        assert_eq!(style.margin_top, 4.0);
        assert_eq!(style.margin_right, 5.0);
        assert_eq!(style.margin_bottom, 6.0);
        assert_eq!(style.margin_left, 7.0);
        assert_eq!(style.padding_top, 6.0);
        assert_eq!(style.padding_right, 8.0);
        assert_eq!(style.padding_bottom, 6.0);
        assert_eq!(style.padding_left, 8.0);
    }

    #[test]
    fn display_css_wide_values_follow_initial_unset_inherit_and_cascade() {
        let document = parse(
            "<html id='root' style='display:inherit'><style>#sheet-important { display:inherit!important }</style><body><div id='parent' style='display:flex'><span id='inherit' style='display:inherit'></span><span id='unset' style='display:unset'></span><span id='initial' style='display:initial'></span><span id='initial-after' style='display:flex;display:initial'></span><span id='inherit-after' style='display:initial;display:inherit'></span><span id='sheet-important' style='display:block'></span><span id='inline-important' style='display:inherit!important;display:block'></span><span id='invalid' style='display:block;display:revert'></span></div><div id='hidden-parent' style='display:none'><span id='hidden-child' style='display:inherit'></span></div></body></html>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let display_for = |target: &str| styles.get(node_with_id(&document, target)).display;

        assert_eq!(display_for("root"), Display::Inline);
        assert_eq!(display_for("parent"), Display::Flex);
        assert_eq!(display_for("inherit"), Display::Flex);
        assert_eq!(display_for("unset"), Display::Inline);
        assert_eq!(display_for("initial"), Display::Inline);
        assert_eq!(display_for("initial-after"), Display::Inline);
        assert_eq!(display_for("inherit-after"), Display::Flex);
        assert_eq!(display_for("sheet-important"), Display::Flex);
        assert_eq!(display_for("inline-important"), Display::Flex);
        assert_eq!(display_for("invalid"), Display::Block);
        assert_eq!(display_for("hidden-parent"), Display::None);
        assert_eq!(display_for("hidden-child"), Display::None);
    }

    #[test]
    fn text_transform_inherits_and_resolves_css_wide_values() {
        let document = parse(
            "<style>#important { text-transform:none!important }</style><div id='parent' style='text-transform:uppercase'><span id='implicit'>child</span><span id='inherit' style='text-transform:inherit'>child</span><span id='unset' style='text-transform:unset'>child</span><span id='initial' style='text-transform:initial'>child</span><span id='reset' style='text-transform:initial;text-transform:uppercase'>child</span><span id='invalid' style='text-transform:none;text-transform:capitalize'>child</span><span id='important' style='text-transform:none'>child</span></div><div id='lower-parent' style='text-transform:lowercase'><span id='lower-implicit'>CHILD</span><span id='lower-inherit' style='text-transform:inherit'>CHILD</span><span id='lower-unset' style='text-transform:unset'>CHILD</span><span id='lower-initial' style='text-transform:initial'>CHILD</span></div><div id='width-parent' style='text-transform:full-width'><span id='width-implicit'>child</span><span id='width-inherit' style='text-transform:inherit'>child</span><span id='width-unset' style='text-transform:unset'>child</span><span id='width-initial' style='text-transform:initial'>child</span></div><div id='kana-parent' style='text-transform:full-size-kana'><span id='kana-implicit'>ぁ</span><span id='kana-inherit' style='text-transform:inherit'>ぁ</span><span id='kana-unset' style='text-transform:unset'>ぁ</span><span id='kana-initial' style='text-transform:initial'>ぁ</span></div><p id='combo' style='text-transform:full-width full-size-kana'>ｧ</p><p id='reverse-combo' style='text-transform:full-size-kana full-width'>ｧ</p><p id='upper-kana-combo' style='text-transform:uppercase full-size-kana'>ｧ</p><p id='default'>child</p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let transform_for =
            |target: &str| styles.get(node_with_id(&document, target)).text_transform;
        let components_for =
            |target: &str| styles.text_transform_components(node_with_id(&document, target));

        assert!(styles.has_lowercase_text_transform());

        assert_eq!(transform_for("parent"), TextTransform::Uppercase);
        assert_eq!(transform_for("implicit"), TextTransform::Uppercase);
        assert_eq!(transform_for("inherit"), TextTransform::Uppercase);
        assert_eq!(transform_for("unset"), TextTransform::Uppercase);
        assert_eq!(transform_for("initial"), TextTransform::None);
        assert_eq!(transform_for("reset"), TextTransform::Uppercase);
        assert_eq!(transform_for("invalid"), TextTransform::None);
        assert_eq!(transform_for("important"), TextTransform::None);
        assert_eq!(transform_for("lower-parent"), TextTransform::Lowercase);
        assert_eq!(transform_for("lower-implicit"), TextTransform::Lowercase);
        assert_eq!(transform_for("lower-inherit"), TextTransform::Lowercase);
        assert_eq!(transform_for("lower-unset"), TextTransform::Lowercase);
        assert_eq!(transform_for("lower-initial"), TextTransform::None);
        assert_eq!(transform_for("width-parent"), TextTransform::FullWidth);
        assert_eq!(transform_for("width-implicit"), TextTransform::FullWidth);
        assert_eq!(transform_for("width-inherit"), TextTransform::FullWidth);
        assert_eq!(transform_for("width-unset"), TextTransform::FullWidth);
        assert_eq!(transform_for("width-initial"), TextTransform::None);
        assert_eq!(transform_for("kana-parent"), TextTransform::FullSizeKana);
        assert_eq!(transform_for("kana-implicit"), TextTransform::FullSizeKana);
        assert_eq!(transform_for("kana-inherit"), TextTransform::FullSizeKana);
        assert_eq!(transform_for("kana-unset"), TextTransform::FullSizeKana);
        assert_eq!(transform_for("kana-initial"), TextTransform::None);
        assert_eq!(transform_for("combo"), TextTransform::FullWidthFullSizeKana);
        assert_eq!(
            transform_for("reverse-combo"),
            TextTransform::FullWidthFullSizeKana
        );
        assert_eq!(transform_for("upper-kana-combo"), TextTransform::Uppercase);
        assert_eq!(
            components_for("upper-kana-combo"),
            TextTransformComponents::new(TextTransformCase::Uppercase, false, true)
        );
        assert_eq!(transform_for("default"), TextTransform::None);
    }

    #[test]
    fn lowercase_context_is_requested_only_for_visible_lowercase_text() {
        let lowercase = parse("<div style='text-transform:lowercase'>text</div>").unwrap();
        assert!(compute_styles(&lowercase).has_lowercase_text_transform());

        let hidden = parse(
            "<div style='display:none;text-transform:lowercase'>hidden</div><span>visible</span>",
        )
        .unwrap();
        assert!(!compute_styles(&hidden).has_lowercase_text_transform());

        let other_case = parse("<div style='text-transform:uppercase'>TEXT</div>").unwrap();
        assert!(!compute_styles(&other_case).has_lowercase_text_transform());
    }

    #[test]
    fn uppercase_full_width_composes_case_and_width_independent_of_keyword_order() {
        let document = parse(
            "<p id='forward' style='text-transform:uppercase full-width'>a</p><p id='reverse' style='text-transform:full-width uppercase'>a</p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let transform_for =
            |target: &str| styles.get(node_with_id(&document, target)).text_transform;
        let forward = transform_for("forward");
        let reverse = transform_for("reverse");

        assert_eq!(forward, reverse);
        assert_eq!(forward, TextTransform::Uppercase);
        assert_eq!(
            styles.text_transform_components(node_with_id(&document, "forward")),
            TextTransformComponents::new(TextTransformCase::Uppercase, true, false)
        );
        assert_eq!(
            styles.text_transform_components(node_with_id(&document, "reverse")),
            TextTransformComponents::new(TextTransformCase::Uppercase, true, false)
        );
    }

    #[test]
    fn lowercase_full_width_composes_case_and_width_independent_of_keyword_order() {
        let document = parse(
            "<p id='forward' style='text-transform:lowercase full-width'>A</p><p id='reverse' style='text-transform:full-width lowercase'>A</p>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let transform_for =
            |target: &str| styles.get(node_with_id(&document, target)).text_transform;
        let forward = transform_for("forward");
        let reverse = transform_for("reverse");

        assert_eq!(forward, reverse);
        assert_eq!(forward, TextTransform::Lowercase);
        assert_eq!(
            styles.text_transform_components(node_with_id(&document, "forward")),
            TextTransformComponents::new(TextTransformCase::Lowercase, true, false)
        );
        assert_eq!(
            styles.text_transform_components(node_with_id(&document, "reverse")),
            TextTransformComponents::new(TextTransformCase::Lowercase, true, false)
        );
    }

    #[test]
    fn lowercase_full_size_kana_composes_case_and_kana_independent_of_keyword_order() {
        let document = parse(
            "<div id='parent' style='text-transform:lowercase full-size-kana'><p id='forward'>Aぁ</p><p id='reverse' style='text-transform:full-size-kana lowercase'>Aぁ</p><p id='inherit' style='text-transform:inherit'>Aぁ</p><p id='initial' style='text-transform:initial'>Aぁ</p></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let node_for = |target: &str| node_with_id(&document, target);
        let exact = TextTransformComponents::new(TextTransformCase::Lowercase, false, true);

        assert_eq!(
            styles.get(node_for("forward")).text_transform,
            TextTransform::Lowercase
        );
        assert_eq!(
            styles.get(node_for("reverse")).text_transform,
            TextTransform::Lowercase
        );
        assert_eq!(
            styles.get(node_for("initial")).text_transform,
            TextTransform::None
        );
        assert_eq!(styles.text_transform_components(node_for("parent")), exact);
        assert_eq!(styles.text_transform_components(node_for("forward")), exact);
        assert_eq!(styles.text_transform_components(node_for("reverse")), exact);
        assert_eq!(styles.text_transform_components(node_for("inherit")), exact);
        assert_eq!(
            styles.text_transform_components(node_for("initial")),
            TextTransformComponents::default()
        );
        let memory = styles.memory_stats();
        assert_eq!(memory.text_transform_override_count, 7);
        assert_eq!(
            memory.text_transform_override_buffer_capacity_bytes,
            styles.text_transform_overrides.capacity()
                * std::mem::size_of::<super::TextTransformOverride>()
        );
    }

    #[test]
    fn case_width_kana_combinations_preserve_exact_components_and_legacy_projection() {
        let document = parse(
            "<div id='parent' style='text-transform:lowercase full-width full-size-kana'><p id='triple' style='text-transform:uppercase full-size-kana full-width'>Aｧ</p><p id='inherit' style='text-transform:inherit'>Aｧ</p><p id='initial' style='text-transform:initial'>Aｧ</p></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let node_for = |target: &str| node_with_id(&document, target);

        assert_eq!(
            styles.get(node_for("parent")).text_transform,
            TextTransform::Lowercase
        );
        assert_eq!(
            styles.get(node_for("triple")).text_transform,
            TextTransform::Uppercase
        );
        assert_eq!(
            styles.get(node_for("inherit")).text_transform,
            TextTransform::Lowercase
        );
        assert_eq!(
            styles.text_transform_components(node_for("parent")),
            TextTransformComponents::new(TextTransformCase::Lowercase, true, true)
        );
        assert_eq!(
            styles.text_transform_components(node_for("triple")),
            TextTransformComponents::new(TextTransformCase::Uppercase, true, true)
        );
        assert_eq!(
            styles.text_transform_components(node_for("inherit")),
            TextTransformComponents::new(TextTransformCase::Lowercase, true, true)
        );
        assert_eq!(
            styles.text_transform_components(node_for("initial")),
            TextTransformComponents::default()
        );
        let memory = styles.memory_stats();
        assert!(memory.text_transform_override_count > 0);
        assert_eq!(
            memory.text_transform_override_buffer_capacity_bytes,
            styles.text_transform_overrides.capacity()
                * std::mem::size_of::<super::TextTransformOverride>()
        );
    }

    #[test]
    fn text_transform_components_remain_compact_and_report_width_flags() {
        let transform = TextTransform::FullWidthFullSizeKana;
        let lowercase_full_width =
            TextTransformComponents::new(TextTransformCase::Lowercase, true, false);
        let uppercase_full_width =
            TextTransformComponents::new(TextTransformCase::Uppercase, true, false);

        assert_eq!(std::mem::size_of::<TextTransform>(), 1);
        assert_eq!(transform.case(), TextTransformCase::None);
        assert!(transform.has_full_width());
        assert!(transform.has_full_size_kana());
        assert_eq!(
            TextTransform::Lowercase.case(),
            TextTransformCase::Lowercase
        );
        assert_eq!(
            TextTransform::Uppercase.case(),
            TextTransformCase::Uppercase
        );
        assert!(TextTransform::FullWidth.has_full_width());
        assert!(!TextTransform::FullWidth.has_full_size_kana());
        assert!(!TextTransform::Uppercase.has_full_width());
        assert!(!TextTransform::FullSizeKana.has_full_width());
        assert_eq!(lowercase_full_width.case(), TextTransformCase::Lowercase);
        assert!(lowercase_full_width.has_full_width());
        assert!(!lowercase_full_width.has_full_size_kana());
        assert_eq!(
            lowercase_full_width.legacy_projection(),
            TextTransform::Lowercase
        );
        assert_eq!(uppercase_full_width.case(), TextTransformCase::Uppercase);
        assert!(uppercase_full_width.has_full_width());
        assert!(!uppercase_full_width.has_full_size_kana());
        assert_eq!(
            uppercase_full_width.legacy_projection(),
            TextTransform::Uppercase
        );
    }

    #[test]
    fn capitalize_text_transform_inherits_without_expanding_legacy_enums() {
        let document = parse(
            "<div id='parent' style='text-transform:capitalize full-width'><span id='inherit'>word</span><span id='initial' style='text-transform:initial'>word</span><span id='width' style='text-transform:full-size-kana capitalize'>word</span></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let node = |id| node_with_id(&document, id);
        let inherited = styles.text_transform_components(node("inherit"));

        assert!(styles.has_capitalize_text_transform());
        assert!(inherited.has_capitalize());
        assert!(inherited.has_full_width());
        assert_eq!(inherited.case(), TextTransformCase::None);
        assert_eq!(
            styles.get(node("parent")).text_transform,
            TextTransform::None
        );
        assert_eq!(
            styles.text_transform_components(node("initial")),
            TextTransformComponents::default()
        );
        assert_eq!(
            styles.text_transform_components(node("width")),
            TextTransformComponents::new_with_capitalize(
                TextTransformCase::None,
                true,
                false,
                true,
            )
        );
    }

    #[test]
    fn text_transform_keeps_the_original_exhaustive_public_enum_surface() {
        use TextTransform::*;

        let discriminant = |transform| match transform {
            None => 0,
            Lowercase => 1,
            Uppercase => 2,
            FullWidth => 3,
            FullSizeKana => 4,
            FullWidthFullSizeKana => 5,
        };
        assert_eq!(
            [
                None,
                Lowercase,
                Uppercase,
                FullWidth,
                FullSizeKana,
                FullWidthFullSizeKana
            ]
            .map(discriminant),
            [0, 1, 2, 3, 4, 5]
        );
    }

    #[test]
    fn box_sizing_defaults_and_author_inline_cascade_are_resolved() {
        let document = parse(
            "<style>.bordered { box-sizing: border-box; } .overridden { box-sizing: border-box; }</style><div id='default'></div><div id='author' class='bordered'><span id='child'></span></div><div id='inline' class='overridden' style='box-sizing: content-box'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);
        let mut default = None;
        let mut author = None;
        let mut inline = None;
        let mut child = None;
        for id in document.node_ids() {
            let Some(NodeKind::Element(element)) = document.node(id).map(|node| node.kind()) else {
                continue;
            };
            let Some(attribute) = element
                .attributes
                .iter()
                .find(|attribute| attribute.name.eq_ignore_ascii_case("id"))
            else {
                continue;
            };
            match attribute.value.as_ref() {
                "default" => default = Some(id),
                "author" => author = Some(id),
                "inline" => inline = Some(id),
                "child" => child = Some(id),
                _ => {}
            }
        }

        assert_eq!(
            styles.get(default.unwrap()).box_sizing,
            BoxSizing::ContentBox
        );
        assert_eq!(styles.get(author.unwrap()).box_sizing, BoxSizing::BorderBox);
        assert_eq!(
            styles.get(inline.unwrap()).box_sizing,
            BoxSizing::ContentBox
        );
        assert_eq!(styles.get(child.unwrap()).box_sizing, BoxSizing::ContentBox);
    }

    #[test]
    fn object_fit_is_non_inherited_and_author_cascade_wins() {
        let document = parse(
            "<style>#parent { object-fit: none; } #author { object-fit: scale-down; } #important { object-fit: scale-down !important; } #important { object-fit: cover; }</style><div id='parent'><img id='child'></div><img id='author'><img id='inline' style='object-fit: scale-down'><img id='important' style='object-fit: cover'>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        assert_eq!(
            styles.get(node_with_id(&document, "parent")).object_fit,
            ObjectFit::None
        );
        assert_eq!(
            styles.get(node_with_id(&document, "child")).object_fit,
            ObjectFit::Fill
        );
        assert_eq!(
            styles.get(node_with_id(&document, "author")).object_fit,
            ObjectFit::ScaleDown
        );
        assert_eq!(
            styles.get(node_with_id(&document, "inline")).object_fit,
            ObjectFit::ScaleDown
        );
        assert_eq!(
            styles.get(node_with_id(&document, "important")).object_fit,
            ObjectFit::ScaleDown
        );
    }

    #[test]
    fn opacity_defaults_to_one_is_non_inherited_and_cascades() {
        let document = parse(
            "<style>#parent { opacity: .25; } #author { opacity: .75; } #important { opacity: .5 !important; } #important { opacity: .9; }</style><div id='parent'><div id='child'></div></div><div id='author'></div><div id='inline' style='opacity: 1e-1'></div><div id='important' style='opacity: .8'></div><div id='default'></div>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        assert_eq!(styles.get(node_with_id(&document, "parent")).opacity, 0.25);
        assert_eq!(styles.get(node_with_id(&document, "child")).opacity, 1.0);
        assert_eq!(styles.get(node_with_id(&document, "author")).opacity, 0.75);
        assert_eq!(styles.get(node_with_id(&document, "inline")).opacity, 0.1);
        assert_eq!(
            styles.get(node_with_id(&document, "important")).opacity,
            0.5
        );
        assert_eq!(styles.get(node_with_id(&document, "default")).opacity, 1.0);
    }

    #[test]
    fn object_position_defaults_to_center_is_non_inherited_and_cascades() {
        let document = parse(
            "<style>#parent { object-position: 10% 90%; } #author { object-position: 12.5% 75%; } #horizontal { object-position: 20%; } #keyword { object-position: top right; } #reversed-keyword { object-position: bottom left; } #mixed-horizontal { object-position: left 20%; } #mixed-vertical { object-position: 20% bottom; } #pixel { object-position: 12px -8px; } #pixel-keyword { object-position: right 4px; } #pixel-reversed { object-position: 4px bottom; } #invalid-mixed { object-position: 20% 80%; object-position: top 25%; } #invalid-pixel { object-position: 30% 70%; object-position: top 8px; } #important { object-position: 100% 0% !important; } #important { object-position: 25% 25%; }</style><div id='parent'><img id='child'></div><img id='default'><img id='author'><img id='inline' style='object-position: 80% 40%'><img id='horizontal'><img id='keyword'><img id='reversed-keyword'><img id='mixed-horizontal'><img id='mixed-vertical'><img id='pixel'><img id='pixel-keyword'><img id='pixel-reversed'><img id='invalid-mixed'><img id='invalid-pixel'><img id='important' style='object-position: 0% 100%'>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        assert_eq!(
            styles
                .get(node_with_id(&document, "parent"))
                .object_position,
            ObjectPosition::new(10.0, 90.0)
        );
        assert_eq!(
            styles.get(node_with_id(&document, "child")).object_position,
            ObjectPosition::CENTER
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "default"))
                .object_position,
            ObjectPosition::CENTER
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "author"))
                .object_position,
            ObjectPosition::new(12.5, 75.0)
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "inline"))
                .object_position,
            ObjectPosition::new(80.0, 40.0)
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "horizontal"))
                .object_position,
            ObjectPosition::new(20.0, 50.0)
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "keyword"))
                .object_position,
            ObjectPosition::new(100.0, 0.0)
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "reversed-keyword"))
                .object_position,
            ObjectPosition::new(0.0, 100.0)
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "mixed-horizontal"))
                .object_position,
            ObjectPosition::new(0.0, 20.0)
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "mixed-vertical"))
                .object_position,
            ObjectPosition::new(20.0, 100.0)
        );
        assert_eq!(
            styles.get(node_with_id(&document, "pixel")).object_position,
            ObjectPosition::from_components(
                LengthPercentage::Length(12.0),
                LengthPercentage::Length(-8.0),
            )
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "pixel-keyword"))
                .object_position,
            ObjectPosition::from_components(
                LengthPercentage::Percentage(100.0),
                LengthPercentage::Length(4.0),
            )
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "pixel-reversed"))
                .object_position,
            ObjectPosition::from_components(
                LengthPercentage::Length(4.0),
                LengthPercentage::Percentage(100.0),
            )
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "invalid-mixed"))
                .object_position,
            ObjectPosition::new(20.0, 80.0)
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "invalid-pixel"))
                .object_position,
            ObjectPosition::new(30.0, 70.0)
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "important"))
                .object_position,
            ObjectPosition::new(100.0, 0.0)
        );
    }

    #[test]
    fn object_position_four_value_percentage_edge_offsets_cascade_atomically() {
        let document = parse(
            "<style>#right-bottom { object-position: right 4px bottom -2px; } #bottom-right { object-position: top 3px left 5px; } #percentage-edge { object-position: bottom -20% left 25%; } #invalid-edge { object-position: right 8px bottom 4px; object-position: right 10px bottom; } #invalid-unit { object-position: left 6px top 2px; object-position: right 2em bottom 4px; } #invalid-percent { object-position: left 6% top 2%; object-position: left 4% top 2px left 3px; }</style><img id='right-bottom'><img id='bottom-right'><img id='percentage-edge'><img id='invalid-edge'><img id='invalid-unit'><img id='invalid-percent'>",
        )
        .unwrap();
        let styles = compute_styles(&document);

        assert_eq!(
            styles
                .get(node_with_id(&document, "right-bottom"))
                .object_position,
            ObjectPosition::from_edge_offsets(4.0, -2.0, true, true)
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "bottom-right"))
                .object_position,
            ObjectPosition::from_edge_offsets(5.0, 3.0, false, false)
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "percentage-edge"))
                .object_position,
            ObjectPosition::from_edge_positions(
                LengthPercentage::Percentage(25.0),
                LengthPercentage::Percentage(-20.0),
                false,
                true,
            )
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "invalid-edge"))
                .object_position,
            ObjectPosition::from_edge_offsets(8.0, 4.0, true, true)
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "invalid-unit"))
                .object_position,
            ObjectPosition::from_edge_offsets(6.0, 2.0, false, false)
        );
        assert_eq!(
            styles
                .get(node_with_id(&document, "invalid-percent"))
                .object_position,
            ObjectPosition::from_edge_positions(
                LengthPercentage::Percentage(6.0),
                LengthPercentage::Percentage(2.0),
                false,
                false,
            )
        );
    }
}
