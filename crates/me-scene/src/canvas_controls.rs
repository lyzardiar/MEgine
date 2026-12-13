//! Authored Canvas controls. Focus, drag, preedit and selection are runtime state.

use crate::{CanvasEntityBinding, RectTransform, RuntimeCanvasEntityBinding};
use bevy_ecs::prelude::*;
use me_base::AssetGuid;
use me_ui::slider_math::{SliderDirection, SliderValues, normalize_slider, sanitize_slider_parameters};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default)]
pub struct RectMask2D {
    pub enabled: bool,
    /// Left, bottom, right and top in local Y-up units.
    pub padding: [f32; 4],
    pub softness: [u32; 2],
}

impl Default for RectMask2D {
    fn default() -> Self { Self { enabled: true, padding: [0.0; 4], softness: [0; 2] } }
}

/// Maximum depth of enabled, valid image masks on one Canvas hierarchy path.
pub const MAX_UI_MASK_DEPTH: u8 = 8;

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default)]
/// Authored image mask backed by the same entity's UiImage.
pub struct UiMask {
    pub enabled: bool,
    pub show_mask_graphic: bool,
    /// Raw author value. The shared runtime evaluates the effective threshold.
    pub alpha_cutoff: f32,
}

impl Default for UiMask {
    fn default() -> Self { Self { enabled: true, show_mask_graphic: true, alpha_cutoff: 0.05 } }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ScrollMovementType {
    #[default]
    Clamped,
    Unrestricted,
}

pub type ScrollRect = ScrollRectData<RuntimeCanvasEntityBinding>;
pub type SerializedScrollRect = ScrollRectData<CanvasEntityBinding>;

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default, bound(deserialize = "B: Deserialize<'de> + Default"))]
pub struct ScrollRectData<B: Send + Sync + 'static> {
    pub enabled: bool,
    pub viewport: B,
    pub content: B,
    pub horizontal: bool,
    pub vertical: bool,
    pub movement_type: ScrollMovementType,
    pub scroll_sensitivity: f32,
    pub drag_threshold_px: f32,
    pub normalized_position: [f32; 2],
}

impl<B: Default + Send + Sync + 'static> Default for ScrollRectData<B> {
    fn default() -> Self {
        Self {
            enabled: true, viewport: B::default(), content: B::default(), horizontal: false, vertical: true,
            movement_type: ScrollMovementType::Clamped, scroll_sensitivity: 24.0, drag_threshold_px: 6.0, normalized_position: [0.0, 1.0],
        }
    }
}

impl<B: Send + Sync + 'static> ScrollRectData<B> {
    pub(crate) fn map_bindings<T: Send + Sync + 'static>(self, mut map: impl FnMut(B) -> T) -> ScrollRectData<T> {
        let Self { enabled, viewport, content, horizontal, vertical, movement_type, scroll_sensitivity, drag_threshold_px, normalized_position } = self;
        ScrollRectData { enabled, viewport: map(viewport), content: map(content), horizontal, vertical, movement_type, scroll_sensitivity, drag_threshold_px, normalized_position }
    }
}

/// Progress starts at the left for a horizontal bar and the top for a vertical bar.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum ScrollbarAxis {
    Horizontal,
    #[default]
    Vertical,
}

pub type UiScrollbar = UiScrollbarData<RuntimeCanvasEntityBinding>;
pub type SerializedUiScrollbar = UiScrollbarData<CanvasEntityBinding>;

#[derive(Component, Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default, bound(deserialize = "B: Deserialize<'de> + Default"))]
pub struct UiScrollbarData<B: Send + Sync + 'static> {
    pub interactable: bool,
    pub axis: ScrollbarAxis,
    pub handle_rect: B,
    pub scroll_rect: B,
    pub value: f32,
    pub size: f32,
}

impl<B: Default + Send + Sync + 'static> Default for UiScrollbarData<B> {
    fn default() -> Self {
        Self { interactable: true, axis: ScrollbarAxis::Vertical, handle_rect: B::default(), scroll_rect: B::default(), value: 0.0, size: 0.25 }
    }
}

impl<B: Send + Sync + 'static> UiScrollbarData<B> {
    /// Independent-mode (value, size). A bound bar derives both from its target geometry.
    pub fn effective_values(&self) -> (f32, f32) {
        fn unit_value(value: f32, fallback: f32) -> f32 {
            if value.is_finite() { value.clamp(0.0, 1.0) } else { fallback }
        }
        (unit_value(self.value, 0.0), unit_value(self.size, 0.25))
    }

    pub fn normalize_values(&mut self) {
        (self.value, self.size) = self.effective_values();
    }

    pub(crate) fn map_bindings<T: Send + Sync + 'static>(self, mut map: impl FnMut(B) -> T) -> UiScrollbarData<T> {
        let Self { interactable, axis, handle_rect, scroll_rect, value, size } = self;
        UiScrollbarData { interactable, axis, handle_rect: map(handle_rect), scroll_rect: map(scroll_rect), value, size }
    }
}

impl<B: Copy + Send + Sync + 'static> UiScrollbarData<B> {
    pub(crate) fn bindings(&self) -> [B; 2] {
        [self.handle_rect, self.scroll_rect]
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum InputLineType {
    #[default]
    SingleLine,
    MultiLineSubmit,
    MultiLineNewline,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum InputContentType {
    #[default]
    Standard,
    IntegerNumber,
    DecimalNumber,
    Password,
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum InputTextBinding {
    #[default]
    None,
    SyncText { target_name: String, prefix: String },
    ScriptCallback { fn_name: String },
}

impl InputTextBinding {
    fn is_none(&self) -> bool { matches!(self, Self::None) }

    /// Sync Text uses exact, unique names across the scene. Never send user
    /// input to an arbitrary sibling or a recycled virtual list instance.
    pub fn sync_target(world: &World, name: &str) -> Result<Entity, &'static str> {
        const MISSING: &str = "No Text matches this name. Sync Text is skipped.";
        if name.trim().is_empty() { return Err("Enter a unique Text name to enable Sync Text."); }
        let mut query = world.try_query_filtered::<(Entity, &crate::SceneName), With<crate::UiText>>().ok_or(MISSING)?;
        let mut targets = query.iter(world).filter(|(entity, target)| target.0 == name && world.get::<crate::TransientSceneEntity>(*entity).is_none());
        let (entity, _) = targets.next().ok_or(MISSING)?;
        if targets.next().is_some() { return Err("Multiple Text objects share this name. Sync Text is skipped."); }
        Ok(entity)
    }
}

/// Appearance of the editing overlays in a focused Canvas Input Field.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct InputFieldEditStyle {
    pub caret_color: [f32; 4],
    pub selection_color: [f32; 4],
    /// Milliseconds per visible or hidden phase. Zero keeps the caret visible.
    pub caret_blink_interval_ms: u32,
    /// Caret thickness in Canvas units.
    #[serde(skip_serializing_if = "InputFieldEditStyle::is_default_caret_width")]
    pub caret_width: u32,
}

impl Default for InputFieldEditStyle {
    fn default() -> Self {
        Self {
            caret_color: [97.0 / 255.0, 175.0 / 255.0, 239.0 / 255.0, 1.0],
            selection_color: [0.24, 0.52, 0.96, 0.38],
            caret_blink_interval_ms: 530,
            caret_width: 2,
        }
    }
}

impl InputFieldEditStyle {
    pub const MAX_CARET_BLINK_INTERVAL_MS: u32 = 5000;
    pub const MIN_CARET_WIDTH: u32 = 1;
    pub const MAX_CARET_WIDTH: u32 = 5;

    fn is_default_caret_width(width: &u32) -> bool {
        *width == Self::default().caret_width
    }

    fn normalized(self) -> Self {
        let default = Self::default();
        Self {
            caret_color: normalize_state_color(self.caret_color, default.caret_color),
            selection_color: normalize_state_color(self.selection_color, default.selection_color),
            caret_blink_interval_ms: self.caret_blink_interval_ms.min(Self::MAX_CARET_BLINK_INTERVAL_MS),
            caret_width: self.caret_width.clamp(Self::MIN_CARET_WIDTH, Self::MAX_CARET_WIDTH),
        }
    }
}

pub type UiInputField = UiInputFieldData<RuntimeCanvasEntityBinding>;
pub type SerializedUiInputField = UiInputFieldData<CanvasEntityBinding>;

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default, bound(deserialize = "B: Deserialize<'de> + Default"))]
pub struct UiInputFieldData<B: Send + Sync + 'static> {
    pub interactable: bool,
    pub text: String,
    pub character_limit: u32,
    pub line_type: InputLineType,
    pub content_type: InputContentType,
    pub read_only: bool,
    pub text_entity: B,
    pub placeholder_entity: B,
    pub normal_color: [f32; 4],
    pub focused_color: [f32; 4],
    pub disabled_color: [f32; 4],
    pub on_value_changed: InputTextBinding,
    pub on_submit: InputTextBinding,
    #[serde(default, skip_serializing_if = "InputTextBinding::is_none")]
    pub on_end_edit: InputTextBinding,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edit_style: Option<InputFieldEditStyle>,
}

impl<B: Default + Send + Sync + 'static> Default for UiInputFieldData<B> {
    fn default() -> Self {
        Self {
            interactable: true, text: String::new(), character_limit: 0, line_type: InputLineType::SingleLine,
            content_type: InputContentType::Standard, read_only: false, text_entity: B::default(), placeholder_entity: B::default(),
            normal_color: [0.08, 0.09, 0.11, 0.95], focused_color: [0.88, 0.94, 1.0, 1.0], disabled_color: [0.09, 0.10, 0.12, 0.45],
            on_value_changed: InputTextBinding::None, on_submit: InputTextBinding::None, on_end_edit: InputTextBinding::None, edit_style: None,
        }
    }
}

impl<B: Send + Sync + 'static> UiInputFieldData<B> {
    pub fn effective_edit_style(&self) -> InputFieldEditStyle {
        self.edit_style.unwrap_or_default().normalized()
    }

    pub fn set_edit_style(&mut self, style: InputFieldEditStyle) {
        let style = style.normalized();
        self.edit_style = (style != InputFieldEditStyle::default()).then_some(style);
    }

    pub(crate) fn map_bindings<T: Send + Sync + 'static>(self, mut map: impl FnMut(B) -> T) -> UiInputFieldData<T> {
        let style = self.effective_edit_style();
        let Self { interactable, text, character_limit, line_type, content_type, read_only, text_entity, placeholder_entity,
            normal_color, focused_color, disabled_color, on_value_changed, on_submit, on_end_edit, .. } = self;
        UiInputFieldData {
            interactable, text, character_limit, line_type, content_type, read_only, text_entity: map(text_entity), placeholder_entity: map(placeholder_entity),
            normal_color, focused_color, disabled_color, on_value_changed, on_submit, on_end_edit,
            edit_style: (style != InputFieldEditStyle::default()).then_some(style),
        }
    }
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum FloatValueBinding {
    #[default]
    None,
    SyncText { target_name: String, prefix: String, decimals: u8 },
    SetSpriteAlpha { target_name: String },
    ScriptCallback { fn_name: String },
    SetCanvasGroupAlpha { target_name: String },
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum BoolValueBinding {
    #[default]
    None,
    SyncText { target_name: String, on_text: String, off_text: String },
    SetEntityActive { target_name: String, invert: bool },
    ScriptCallback { fn_name: String },
    SetCanvasGroupInteractable { target_name: String, invert: bool },
    SetCanvasGroupBlocksRaycasts { target_name: String, invert: bool },
}

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum IntValueBinding {
    #[default]
    None,
    SyncText {
        target_name: String,
        prefix: String,
        #[serde(default)]
        use_option_text: bool,
    },
    ScriptCallback { fn_name: String },
}

pub fn normalize_state_color(color: [f32; 4], default: [f32; 4]) -> [f32; 4] {
    std::array::from_fn(|i| if color[i].is_finite() { color[i] } else { default[i] }.clamp(0.0, 1.0))
}

#[derive(Component, Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct UiToggleGroup {
    pub enabled: bool,
    pub allow_switch_off: bool,
}

impl Default for UiToggleGroup {
    fn default() -> Self { Self { enabled: true, allow_switch_off: false } }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[serde(default)]
pub struct DropdownOption {
    pub text: String,
    pub sprite_guid: Option<AssetGuid>,
    pub sprite_path: String,
    pub sprite_slice_id: u32,
    pub interactable: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub localization_key: String,
}

impl Default for DropdownOption {
    fn default() -> Self {
        Self { text: String::new(), sprite_guid: None, sprite_path: String::new(), sprite_slice_id: 0, interactable: true, localization_key: String::new() }
    }
}

pub const DROPDOWN_MAX_OPTIONS: usize = 1024;

pub fn normalize_dropdown_value(value: i32, option_count: usize) -> i32 {
    let count = option_count.min(DROPDOWN_MAX_OPTIONS);
    if count == 0 { -1 } else { value.clamp(0, count as i32 - 1) }
}

pub fn normalize_dropdown_max_visible_items(items: u32) -> u32 { items.clamp(1, 32) }

pub fn normalize_dropdown_item_height(height: f32) -> f32 {
    if height.is_finite() { height.max(16.0) } else { 32.0 }
}

pub type UiSlider = UiSliderData<RuntimeCanvasEntityBinding>;
pub type SerializedUiSlider = UiSliderData<CanvasEntityBinding>;

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default, bound(deserialize = "B: Deserialize<'de> + Default"))]
pub struct UiSliderData<B: Send + Sync + 'static> {
    pub interactable: bool,
    pub direction: SliderDirection,
    pub min_value: f32,
    pub max_value: f32,
    pub whole_numbers: bool,
    pub value: f32,
    pub step_size: f32,
    pub fill_rect: B,
    pub handle_rect: B,
    pub target_graphic: B,
    pub normal_color: [f32; 4],
    pub hovered_color: [f32; 4],
    pub pressed_color: [f32; 4],
    pub focused_color: [f32; 4],
    pub disabled_color: [f32; 4],
    pub on_value_changed: FloatValueBinding,
}

impl<B: Default + Send + Sync + 'static> Default for UiSliderData<B> {
    fn default() -> Self {
        Self {
            interactable: true,
            direction: SliderDirection::default(),
            min_value: 0.0,
            max_value: 1.0,
            whole_numbers: false,
            value: 0.0,
            step_size: 0.0,
            fill_rect: B::default(),
            handle_rect: B::default(),
            target_graphic: B::default(),
            normal_color: [1.0; 4],
            hovered_color: [0.92, 0.95, 1.0, 1.0],
            pressed_color: [0.76, 0.80, 0.88, 1.0],
            focused_color: crate::canvas_navigation::default_focused_color(),
            disabled_color: [0.55, 0.55, 0.58, 0.65],
            on_value_changed: FloatValueBinding::None,
        }
    }
}

impl<B: Send + Sync + 'static> UiSliderData<B> {
    pub fn effective_values(&self) -> SliderValues {
        normalize_slider(self.min_value, self.max_value, self.whole_numbers, self.value, self.step_size)
    }

    pub fn normalize_values(&mut self) {
        let values = self.effective_values();
        (self.min_value, self.max_value, self.step_size) = sanitize_slider_parameters(self.min_value, self.max_value, self.step_size);
        self.value = values.effective_value;
    }
    pub(crate) fn map_bindings<T: Send + Sync + 'static>(self, mut map: impl FnMut(B) -> T) -> UiSliderData<T> {
        UiSliderData {
            interactable: self.interactable,
            direction: self.direction,
            min_value: self.min_value,
            max_value: self.max_value,
            whole_numbers: self.whole_numbers,
            value: self.value,
            step_size: self.step_size,
            fill_rect: map(self.fill_rect),
            handle_rect: map(self.handle_rect),
            target_graphic: map(self.target_graphic),
            normal_color: self.normal_color,
            hovered_color: self.hovered_color,
            pressed_color: self.pressed_color,
            focused_color: self.focused_color,
            disabled_color: self.disabled_color,
            on_value_changed: self.on_value_changed,
        }
    }
}

impl<B: Copy + Send + Sync + 'static> UiSliderData<B> {
    pub(crate) fn bindings(&self) -> [B; 3] {
        [self.fill_rect, self.handle_rect, self.target_graphic]
    }
}

pub type UiToggle = UiToggleData<RuntimeCanvasEntityBinding>;
pub type SerializedUiToggle = UiToggleData<CanvasEntityBinding>;

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default, bound(deserialize = "B: Deserialize<'de> + Default"))]
pub struct UiToggleData<B: Send + Sync + 'static> {
    pub interactable: bool,
    pub is_on: bool,
    pub group: B,
    pub graphic: B,
    pub target_graphic: B,
    pub normal_color: [f32; 4],
    pub hovered_color: [f32; 4],
    pub pressed_color: [f32; 4],
    pub focused_color: [f32; 4],
    pub disabled_color: [f32; 4],
    pub on_value_changed: BoolValueBinding,
    #[serde(skip_serializing_if = "crate::SelectableTransition::is_default")]
    pub transition: crate::SelectableTransition,
    #[serde(skip_serializing_if = "crate::CanvasSpriteSlots::is_empty")]
    pub sprites: crate::CanvasSpriteSlots,
    #[serde(skip_serializing_if = "crate::CanvasSpriteSlots::is_empty")]
    pub on_sprites: crate::CanvasSpriteSlots,
}

impl<B: Default + Send + Sync + 'static> Default for UiToggleData<B> {
    fn default() -> Self {
        Self {
            interactable: true,
            is_on: false,
            group: B::default(),
            graphic: B::default(),
            target_graphic: B::default(),
            normal_color: [1.0; 4],
            hovered_color: [0.92, 0.95, 1.0, 1.0],
            pressed_color: [0.76, 0.80, 0.88, 1.0],
            focused_color: crate::canvas_navigation::default_focused_color(),
            disabled_color: [0.55, 0.55, 0.58, 0.65],
            on_value_changed: BoolValueBinding::None,
            transition: Default::default(), sprites: Default::default(), on_sprites: Default::default(),
        }
    }
}

impl<B: Send + Sync + 'static> UiToggleData<B> {
    pub(crate) fn map_bindings<T: Send + Sync + 'static>(self, mut map: impl FnMut(B) -> T) -> UiToggleData<T> {
        UiToggleData {
            interactable: self.interactable,
            is_on: self.is_on,
            group: map(self.group),
            graphic: map(self.graphic),
            target_graphic: map(self.target_graphic),
            normal_color: self.normal_color,
            hovered_color: self.hovered_color,
            pressed_color: self.pressed_color,
            focused_color: self.focused_color,
            disabled_color: self.disabled_color,
            on_value_changed: self.on_value_changed,
            transition: self.transition, sprites: self.sprites, on_sprites: self.on_sprites,
        }
    }
}

impl<B: Copy + Send + Sync + 'static> UiToggleData<B> {
    pub(crate) fn bindings(&self) -> [B; 3] {
        [self.group, self.graphic, self.target_graphic]
    }
}

pub type UiDropdown = UiDropdownData<RuntimeCanvasEntityBinding>;
pub type SerializedUiDropdown = UiDropdownData<CanvasEntityBinding>;

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default, bound(deserialize = "B: Deserialize<'de> + Default, O: Deserialize<'de>"))]
pub struct UiDropdownData<B: Send + Sync + 'static, O: Send + Sync + 'static = DropdownOption> {
    pub interactable: bool,
    pub options: Vec<O>,
    pub value: i32,
    pub placeholder_text: String,
    pub max_visible_items: u32,
    pub item_height: f32,
    pub caption_text: B,
    pub caption_image: B,
    pub target_graphic: B,
    pub normal_color: [f32; 4],
    pub hovered_color: [f32; 4],
    pub pressed_color: [f32; 4],
    pub focused_color: [f32; 4],
    pub disabled_color: [f32; 4],
    pub on_value_changed: IntValueBinding,
}

impl<B: Default + Send + Sync + 'static, O: Send + Sync + 'static> Default for UiDropdownData<B, O> {
    fn default() -> Self {
        Self {
            interactable: true,
            options: Vec::new(),
            value: 0,
            placeholder_text: "Select...".into(),
            max_visible_items: 6,
            item_height: 32.0,
            caption_text: B::default(),
            caption_image: B::default(),
            target_graphic: B::default(),
            normal_color: [1.0; 4],
            hovered_color: [0.92, 0.95, 1.0, 1.0],
            pressed_color: [0.76, 0.80, 0.88, 1.0],
            focused_color: crate::canvas_navigation::default_focused_color(),
            disabled_color: [0.55, 0.55, 0.58, 0.65],
            on_value_changed: IntValueBinding::None,
        }
    }
}

impl<B: Send + Sync + 'static, O: Send + Sync + 'static> UiDropdownData<B, O> {
    pub fn effective_value(&self) -> i32 { normalize_dropdown_value(self.value, self.options.len()) }

    pub fn effective_max_visible_items(&self) -> u32 { normalize_dropdown_max_visible_items(self.max_visible_items) }

    pub fn effective_item_height(&self) -> f32 { normalize_dropdown_item_height(self.item_height) }

    pub fn normalize_values(&mut self) {
        self.options.truncate(DROPDOWN_MAX_OPTIONS);
        self.value = self.effective_value();
        self.max_visible_items = self.effective_max_visible_items();
        self.item_height = self.effective_item_height();
    }
    pub(crate) fn map_bindings<T: Send + Sync + 'static>(self, map: impl FnMut(B) -> T) -> UiDropdownData<T, O> {
        self.map_options_and_bindings(|option| option, map)
    }

    pub(crate) fn map_options_and_bindings<T: Send + Sync + 'static, P: Send + Sync + 'static>(self, options: impl FnMut(O) -> P, mut map: impl FnMut(B) -> T) -> UiDropdownData<T, P> {
        UiDropdownData {
            interactable: self.interactable,
            options: self.options.into_iter().map(options).collect(),
            value: self.value,
            placeholder_text: self.placeholder_text,
            max_visible_items: self.max_visible_items,
            item_height: self.item_height,
            caption_text: map(self.caption_text),
            caption_image: map(self.caption_image),
            target_graphic: map(self.target_graphic),
            normal_color: self.normal_color,
            hovered_color: self.hovered_color,
            pressed_color: self.pressed_color,
            focused_color: self.focused_color,
            disabled_color: self.disabled_color,
            on_value_changed: self.on_value_changed,
        }
    }
}

impl<B: Copy + Send + Sync + 'static, O: Send + Sync + 'static> UiDropdownData<B, O> {
    pub(crate) fn bindings(&self) -> [B; 3] {
        [self.caption_text, self.caption_image, self.target_graphic]
    }
}
