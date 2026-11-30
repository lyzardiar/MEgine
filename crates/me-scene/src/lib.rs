//! MEngine v2 Layer-3 Scene & Unified TransactionLog crate.
//!
//! Owns `.mscene.ron` (human-editable source), `rkyv` `.mscene.bin` (fast cooked runtime),
//! Prefab instantiation/overrides, World snapshot/restore (for instant Play Mode), and
//! the engine's single `TransactionLog` shared by `me-agent` and `me-editor` (`Ctrl+Z`).

pub mod animation_2d;
mod canvas;
pub use animation_2d::{AnimationDriver2D, AnimationPlayer2D, AnimationTarget2D, RuntimeAnimationTarget2D, SerializedAnimationBinding2D, SerializedAnimationPlayer2D};
mod canvas_layout;
pub mod format;
mod hierarchy;
pub mod transaction;

pub use canvas::{ButtonClickBinding, CanvasCameraBinding, CanvasRenderMode, CanvasScaleMode, CanvasScaler, RectTransform, RuntimeCanvasCameraBinding, UiButton, UiCanvas, UiImage, UiText, UiTextAlignH, UiTextAlignV};
pub use canvas_layout::{GridConstraint, GridLayout, GridStartAxis, GridStartCorner, LayoutAlignment, LayoutGroupKind, LayoutPadding, LinearLayout, UiLayoutElement, UiLayoutGroup};
pub use format::{
    capture_scene_snapshot, instantiate_prefab, load_scene_bin, load_scene_ron,
    restore_scene_snapshot, save_scene_bin, save_scene_ron, EntityRecord, PrefabAsset,
    PrefabOverride, SceneActive, SceneAsset, SceneLayer, SceneName, SceneStatic, SceneTag,
    SerializedLight2D, SerializedShadowCaster2D,
    SCENE_SCHEMA_VERSION, SerializedCamera3D, SerializedRectTransform, SerializedSpriteRenderer, SerializedUiButton,
    SerializedUiCanvas, SerializedUiImage, SerializedUiText,
};
pub use me_ecs::{HierarchyOrder, SiblingIndex, SiblingOrdinal, sibling_sort_key};
pub use transaction::{
    CommittedTransaction, DryRunReport, SceneOp, SceneSubtree, TransactionBatch, TransactionLog, TxError, capture_scene_subtree,
};

use me_app::{App, Plugin, Stage};

pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn name(&self) -> &'static str {
        "me.scene"
    }

    fn build(&self, app: &mut App) {
        app.insert_resource(TransactionLog::default()).add_systems(Stage::PostUpdate, hierarchy::sync_hierarchy_order);
    }
}
