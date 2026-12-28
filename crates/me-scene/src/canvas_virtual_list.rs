//! Authored list configuration and runtime-only row data.

use crate::{CanvasEntityBinding, RectTransform, RuntimeCanvasEntityBinding};
use crate::LayoutPadding;
use bevy_ecs::prelude::*;
pub use me_base::virtual_list_identity::VirtualRowKey;
use me_base::virtual_list_math::{DEFAULT_MAX_POOL_EXTRA, DEFAULT_OVERSCAN_ROWS, DEFAULT_ROW_HEIGHT, MAX_OVERSCAN_ROWS, MAX_POOL_EXTRA_LIMIT, MAX_VIRTUAL_LIST_ITEMS, MAX_VIRTUAL_METRIC, MIN_ROW_HEIGHT};
use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

pub type UiVirtualList = UiVirtualListData<RuntimeCanvasEntityBinding>;
pub type SerializedUiVirtualList = UiVirtualListData<CanvasEntityBinding>;

#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
pub enum VirtualListRowBinding {
    #[default]
    None,
    FormatChildText { child_name: String, template: String },
}

/// Marks runtime-only scene entities, including every node in a pooled row.
#[derive(Component, Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct TransientSceneEntity;

#[derive(Component, Clone, Debug, PartialEq, Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize)]
#[require(RectTransform)]
#[serde(default, bound(deserialize = "B: Deserialize<'de> + Default"))]
pub struct UiVirtualListData<B: Send + Sync + 'static> {
    pub enabled: bool,
    pub scroll_rect: B,
    pub row_template: B,
    pub item_count: u32,
    pub row_height: f32,
    pub row_spacing: f32,
    pub padding: LayoutPadding,
    pub overscan_rows: u32,
    pub max_pool_extra: u32,
    pub on_bind_row: VirtualListRowBinding,
}

impl<B: Default + Send + Sync + 'static> Default for UiVirtualListData<B> {
    fn default() -> Self {
        Self { enabled: true, scroll_rect: B::default(), row_template: B::default(), item_count: 0,
            row_height: DEFAULT_ROW_HEIGHT, row_spacing: 0.0, padding: LayoutPadding::default(),
            overscan_rows: DEFAULT_OVERSCAN_ROWS, max_pool_extra: DEFAULT_MAX_POOL_EXTRA, on_bind_row: VirtualListRowBinding::None }
    }
}

impl<B: Send + Sync + 'static> UiVirtualListData<B> {
    pub fn normalize_values(&mut self) {
        let metric = |value: f32, fallback, min| if value.is_finite() { value.clamp(min, MAX_VIRTUAL_METRIC) } else { fallback };
        self.item_count = self.item_count.min(MAX_VIRTUAL_LIST_ITEMS as u32);
        self.row_height = metric(self.row_height, DEFAULT_ROW_HEIGHT, MIN_ROW_HEIGHT);
        self.row_spacing = metric(self.row_spacing, 0.0, 0.0);
        let LayoutPadding { left, right, top, bottom } = self.padding;
        self.padding = LayoutPadding { left: metric(left, 0.0, 0.0), right: metric(right, 0.0, 0.0), top: metric(top, 0.0, 0.0), bottom: metric(bottom, 0.0, 0.0) };
        self.overscan_rows = self.overscan_rows.min(MAX_OVERSCAN_ROWS);
        self.max_pool_extra = self.max_pool_extra.min(MAX_POOL_EXTRA_LIMIT);
    }

    pub(crate) fn map_bindings<T: Send + Sync + 'static>(self, mut map: impl FnMut(B) -> T) -> UiVirtualListData<T> {
        let Self { enabled, scroll_rect, row_template, item_count, row_height, row_spacing, padding, overscan_rows, max_pool_extra, on_bind_row } = self;
        UiVirtualListData { enabled, scroll_rect: map(scroll_rect), row_template: map(row_template), item_count, row_height, row_spacing, padding, overscan_rows, max_pool_extra, on_bind_row }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum VirtualRowValue {
    Bool(bool),
    I32(i32),
    F32(f32),
    Text(String),
    Color([f32; 4]),
    Sprite { guid: Option<me_base::AssetGuid>, path: String, slice_id: u32 },
}

#[derive(Clone, Debug, PartialEq)]
pub struct VirtualRowRecord {
    pub key: VirtualRowKey,
    pub interactable: bool,
    pub fields: BTreeMap<String, VirtualRowValue>,
}

#[derive(Component, Clone, Debug, Default)]
pub struct VirtualListRuntimeData {
    pub items: Vec<VirtualRowRecord>,
    pub key_to_index: HashMap<VirtualRowKey, usize>,
    pub data_revision: u64,
    pub payload_revisions: HashMap<VirtualRowKey, u64>,
}

#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct VirtualListRowInstance {
    pub list_owner: Entity,
    pub bound_key: Option<VirtualRowKey>,
    pub bound_index: Option<usize>,
    pub generation: u64,
    pub slot_serial: u32,
}
