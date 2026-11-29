//! MEngine v2 Layer-3 Scene & Unified TransactionLog crate.
//!
//! Owns `.mscene.ron` (human-editable source), `rkyv` `.mscene.bin` (fast cooked runtime),
//! Prefab instantiation/overrides, World snapshot/restore (for instant Play Mode), and
//! the engine's single `TransactionLog` shared by `me-agent` and `me-editor` (`Ctrl+Z`).

pub mod format;
pub mod transaction;

pub use format::{
    capture_scene_snapshot, instantiate_prefab, load_scene_bin, load_scene_ron,
    restore_scene_snapshot, save_scene_bin, save_scene_ron, EntityRecord, PrefabAsset,
    PrefabOverride, SceneActive, SceneAsset, SceneLayer, SceneName, SceneStatic, SceneTag,
    SCENE_SCHEMA_VERSION,
};
pub use transaction::{
    CommittedTransaction, DryRunReport, SceneOp, TransactionBatch, TransactionLog, TxError,
};

use me_app::{App, Plugin};

pub struct ScenePlugin;

impl Plugin for ScenePlugin {
    fn name(&self) -> &'static str {
        "me.scene"
    }

    fn build(&self, app: &mut App) {
        app.insert_resource(TransactionLog::default());
    }
}
