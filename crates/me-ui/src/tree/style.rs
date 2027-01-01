//! Style, widget kind, and Taffy layout style types for `UiTree`.

use crate::text::{FontKind, TextAlign};
use taffy::prelude::*;

/// A full-width, node-local horizontal rectangle. Its geometry has no layout or hit-test cost.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiPaintBand {
    pub top: f32,
    pub bottom: f32,
    pub color: [f32; 4],
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum FlexDir {
    #[default]
    Column,
    Row,
}

/// Cross-axis (`align-items`) / main-axis (`justify-content`) alignment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Align {
    Start,
    Center,
    End,
    Stretch,
    SpaceBetween,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiStyle {
    pub direction: FlexDir,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub flex_grow: f32,
    pub padding: f32,
    pub gap: f32,
    pub corner_radius: f32,
    pub border_width: f32,
    pub shadow_blur: f32,
    pub fill_color: [f32; 4],
    pub border_color: [f32; 4],
    pub text_color: [f32; 4],
    pub gradient_end_color: Option<[f32; 4]>,
    pub gradient_direction: [f32; 2],
    pub gradient_checker_px: f32,
    pub clip_children: bool,
    /// When true, renders in the top overlay layer ABOVE 3D viewports (for floating HUDs).
    pub overlay: bool,
    pub hit_test_transparent: bool,
    /// When true, renders in the topmost popup layer ABOVE both 3D viewports and floating HUDs (menus, modals, color pickers).
    pub popup: bool,
    /// Optional absolute `(x, y)` offset within parent (for floating HUDs, dropdowns, popovers).
    pub absolute_pos: Option<[f32; 2]>,
    /// When true, left-align button text instead of centering (for hierarchy trees, menus, fold headers).
    pub text_align_left: bool,
    /// Explicit text alignment (overrides `text_align_left` unless `Auto`). Explicit modes use
    /// `pad`/`padding` as the inset and vertically center the line.
    pub text_align: TextAlign,
    /// Font role for Label / Button / TextInput text.
    pub font: FontKind,
    /// Button / TextInput font size (0 = default 12px). Labels use their own `font_size`.
    pub font_size: f32,
    /// Single-line text truncated with `…` instead of wrapping.
    pub ellipsis: bool,
    /// `align-items` for children (None = taffy default stretch).
    pub align_items: Option<Align>,
    /// `justify-content` for children.
    pub justify: Option<Align>,
    /// Per-side padding `[left, top, right, bottom]`, overrides `padding` when set.
    pub pad: Option<[f32; 4]>,
    /// Allow shrinking below the fixed size when the parent is too small.
    pub flex_shrink: f32,
}

impl Default for UiStyle {
    fn default() -> Self {
        Self {
            direction: FlexDir::Column,
            width: None,
            height: None,
            flex_grow: 0.0,
            padding: 0.0,
            gap: 4.0,
            corner_radius: 6.0,
            border_width: 0.0,
            shadow_blur: 0.0,
            fill_color: [0.0; 4],
            border_color: [0.0; 4],
            text_color: [0.92, 0.94, 0.98, 1.0],
            gradient_end_color: None,
            gradient_direction: [1.0, 0.0],
            gradient_checker_px: 0.0,
            clip_children: false,
            overlay: false,
            hit_test_transparent: false,
            popup: false,
            absolute_pos: None,
            text_align_left: false,
            text_align: TextAlign::Auto,
            font: FontKind::Sans,
            font_size: 0.0,
            ellipsis: false,
            align_items: None,
            justify: None,
            pad: None,
            flex_shrink: 1.0,
        }
    }
}

impl UiStyle {
    /// Effective `[left, top, right, bottom]` padding.
    pub fn padding_sides(&self) -> [f32; 4] {
        self.pad.unwrap_or([self.padding; 4])
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum WidgetKind {
    Panel,
    Label { text: String, font_size: f32 },
    Button { label: String, hovered: bool, pressed: bool },
    Toggle { label: String, checked: bool },
    Slider { label: String, value: f32, min: f32, max: f32 },
    TextInput { value: String, placeholder: String, focused: bool, ime_preedit: String },
    /// Zero-copy GPU viewport surface slot ID bound directly to a `me-gpu` `ViewTarget`.
    ViewportSlot { view_id: u32, title: String },
    /// Single glyph from the embedded Lucide icon font, centered in the rect.
    Icon { glyph: char, size: f32 },
}

/// Only values passed to Taffy. Float bits are kept to detect exact changes,
/// including signed zero. Names, widget contents and paint styles stay frame-local.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LayoutStyle {
    direction: FlexDir,
    width: Option<u32>,
    height: Option<u32>,
    flex_grow: u32,
    flex_shrink: u32,
    gap: u32,
    pad: [u32; 4],
    absolute_pos: Option<[u32; 2]>,
    align_items: Option<Align>,
    justify: Option<Align>,
}

impl From<&UiStyle> for LayoutStyle {
    fn from(style: &UiStyle) -> Self {
        Self {
            direction: style.direction,
            width: style.width.map(f32::to_bits),
            height: style.height.map(f32::to_bits),
            flex_grow: style.flex_grow.to_bits(),
            flex_shrink: style.flex_shrink.to_bits(),
            gap: style.gap.to_bits(),
            pad: style.padding_sides().map(f32::to_bits),
            absolute_pos: style.absolute_pos.map(|point| point.map(f32::to_bits)),
            align_items: style.align_items,
            justify: style.justify,
        }
    }
}

impl LayoutStyle {
    pub(super) fn taffy(&self) -> Style {
        let s = self;
        let (position, inset) =
            if let Some([x, y]) = s.absolute_pos.map(|point| point.map(f32::from_bits)) {
                (
                    Position::Absolute,
                    Rect {
                        left: LengthPercentageAuto::length(x),
                        top: LengthPercentageAuto::length(y),
                        right: LengthPercentageAuto::auto(),
                        bottom: LengthPercentageAuto::auto(),
                    },
                )
            } else {
                (Position::Relative, Rect::auto())
            };
        let map_align = |a: Align| match a {
            Align::Start => AlignItems::FLEX_START,
            Align::Center => AlignItems::CENTER,
            Align::End => AlignItems::FLEX_END,
            Align::Stretch | Align::SpaceBetween => AlignItems::STRETCH,
        };
        let map_justify = |a: Align| match a {
            Align::Start | Align::Stretch => JustifyContent::FLEX_START,
            Align::Center => JustifyContent::CENTER,
            Align::End => JustifyContent::FLEX_END,
            Align::SpaceBetween => JustifyContent::SPACE_BETWEEN,
        };
        let [pl, pt, pr, pb] = s.pad.map(f32::from_bits);
        let base: Style = Style::default();
        Style {
            display: Display::Flex,
            position,
            inset,
            flex_direction: match s.direction {
                FlexDir::Column => FlexDirection::Column,
                FlexDir::Row => FlexDirection::Row,
            },
            flex_grow: f32::from_bits(s.flex_grow),
            flex_shrink: f32::from_bits(s.flex_shrink),
            align_items: s.align_items.map(map_align).unwrap_or(base.align_items),
            justify_content: s.justify.map(map_justify).unwrap_or(base.justify_content),
            size: Size {
                width: s
                    .width
                    .map(f32::from_bits)
                    .map(Dimension::length)
                    .unwrap_or_else(Dimension::auto),
                height: s
                    .height
                    .map(f32::from_bits)
                    .map(Dimension::length)
                    .unwrap_or_else(Dimension::auto),
            },
            min_size: Size {
                width: if f32::from_bits(s.flex_shrink) > 1.5 {
                    LengthPercentageAuto::length(0.0)
                } else {
                    LengthPercentageAuto::auto()
                },
                height: if f32::from_bits(s.flex_shrink) > 1.5 {
                    LengthPercentageAuto::length(0.0)
                } else {
                    LengthPercentageAuto::auto()
                },
            },
            padding: Rect {
                left: LengthPercentage::length(pl),
                right: LengthPercentage::length(pr),
                top: LengthPercentage::length(pt),
                bottom: LengthPercentage::length(pb),
            },
            gap: Size::length(f32::from_bits(s.gap)),
            ..Default::default()
        }
    }
}
