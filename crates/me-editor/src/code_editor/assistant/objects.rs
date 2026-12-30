//! Explicit Chat object attachments expose a bounded projection of one scene entity.
use crate::{inspector_panel::script_actions::scene_owner, state::EditorState};
use me_app::App;
use me_ecs::{Entity, LocalTransform, ParentEntity, SceneActive, SceneRecordId, SceneStatic, bevy_ecs::{resource::IsResource, world::{EntityRef, WorldId}}, tilemap::{Grid2D, Tilemap}};
use me_physics::{Collider2D, Collider3D, RigidBody2D, RigidBody3D};
use me_render::{Camera3D, DirectionalLight, MeshRenderer, PointLight, SpriteRenderer};
use me_scene::{RectTransform, SceneName, UiButton, UiCanvas, UiImage, UiText};
use me_script::model::ScriptComponents;
use serde_json::json;
use std::path::PathBuf;

const NAME_LIMIT: usize = 96;
const SCRIPT_LIMIT: usize = 16;

#[derive(Clone)]
pub(crate) struct ObjectSnapshot {
    pub(crate) label: String,
    pub(crate) entity: Entity,
    pub(crate) source: String,
    document: DocumentIdentity,
    component_versions: Vec<(u32, u32)>,
    parent: Option<Entity>,
}

#[derive(Clone, PartialEq)]
struct DocumentIdentity {
    world: WorldId,
    project: PathBuf,
    scene_path: Option<PathBuf>,
    scene_name: String,
    scene_revision: Option<(PathBuf, blake3::Hash)>,
    prefab: bool,
    playing: bool,
}

impl DocumentIdentity {
    fn current(state: &EditorState, app: &App) -> Self {
        Self {
            world: app.world.id(),
            project: state.project_root.clone(),
            scene_path: state.active_scene_path.clone(),
            scene_name: state.active_scene_name.clone(),
            scene_revision: state.scene_document.scene_disk_revision.clone(),
            prefab: state.scene_document.prefab_document.is_some(),
            playing: state.is_playing,
        }
    }
}

impl ObjectSnapshot {
    pub(crate) fn capture(state: &EditorState, app: &App, entity: Entity) -> Result<Self, String> {
        let row = app.world.get_entity(entity).map_err(|_| "The attached object no longer exists.")?;
        if !eligible(app, &row) { return Err("The object no longer belongs to the open scene.".into()); }
        let transform = row.get::<LocalTransform>().ok_or("The attached object has no local transform.")?;
        let name = object_name(&row);
        let label = object_label(entity, &name);
        let mut kinds = Vec::new();
        let mut component_versions = Vec::new();
        macro_rules! record_components {
            ($($ty:ty),+ $(,)?) => {
                $(if let Some(ticks) = row.get_change_ticks::<$ty>() {
                    component_versions.push((ticks.added.get(), ticks.changed.get()));
                    kinds.push(stringify!($ty));
                })+
            };
        }
        record_components!(LocalTransform, MeshRenderer, SpriteRenderer, Camera3D, DirectionalLight, PointLight,
            RigidBody2D, RigidBody3D, Collider2D, Collider3D, Grid2D, Tilemap, RectTransform, UiCanvas, UiImage,
            UiText, UiButton, ScriptComponents);
        for ticks in [
            row.get_change_ticks::<SceneName>(), row.get_change_ticks::<SceneRecordId>(),
            row.get_change_ticks::<ParentEntity>(), row.get_change_ticks::<SceneActive>(), row.get_change_ticks::<SceneStatic>(),
        ] {
            component_versions.push(ticks.map_or((u32::MAX, u32::MAX), |ticks| (ticks.added.get(), ticks.changed.get())));
        }
        let slots = row.get::<ScriptComponents>().map_or(&[][..], |scripts| scripts.slots.as_slice());
        let scripts: Vec<_> = slots.iter().take(SCRIPT_LIMIT).map(|slot| {
            let file = slot.script_path.rsplit(['/', '\\', ':']).next().unwrap_or_default();
            json!({"name": bounded_name(file, "Unnamed script"), "enabled": slot.enabled})
        }).collect();
        let source = json!({
            "name": name,
            "entity_id": format!("{:016x}", entity.to_bits()),
            "scene_record_id": row.get::<SceneRecordId>().map(|record| record.0.to_string()),
            "local_transform": {
                "translation": transform.translation,
                "rotation_xyzw": transform.rotation,
                "scale": transform.scale,
            },
            "component_types": kinds,
            "scripts": scripts,
            "omitted_script_count": slots.len().saturating_sub(SCRIPT_LIMIT),
        }).to_string();
        let parent = row.get::<ParentEntity>().map(|parent| parent.0);
        Ok(Self { label, entity, source, document: DocumentIdentity::current(state, app), component_versions, parent })
    }

    pub(crate) fn validate(&self, state: &EditorState, app: &App) -> Result<(), String> {
        if self.document != DocumentIdentity::current(state, app) { return Err("The project or scene changed. Attach the object again.".into()); }
        let current = Self::capture(state, app, self.entity)?;
        if self.source != current.source || self.parent != current.parent || self.component_versions != current.component_versions {
            return Err("The object changed. Attach it again to share the current snapshot.".into());
        }
        Ok(())
    }
}

pub(crate) fn choices(app: &App) -> Vec<(Entity, String)> {
    let mut entries: Vec<_> = app.world.iter_entities().filter(|row| eligible(app, row))
        .map(|row| (row.id(), object_name(&row))).collect();
    entries.sort_unstable_by(|left, right| left.1.cmp(&right.1).then_with(|| left.0.to_bits().cmp(&right.0.to_bits())));
    entries.into_iter().map(|(entity, name)| (entity, object_label(entity, &name))).collect()
}

fn eligible(app: &App, row: &EntityRef<'_>) -> bool {
    scene_owner(app, row.id()) && !row.contains::<IsResource>()
}

fn object_name(row: &EntityRef<'_>) -> String {
    bounded_name(row.get::<SceneName>().map_or("", |name| &name.0), "Unnamed object")
}

fn object_label(entity: Entity, name: &str) -> String {
    format!("#{} {name}", entity.index())
}

fn bounded_name(text: &str, fallback: &str) -> String {
    let mut chars = text.trim().chars();
    let mut result: String = chars.by_ref().take(NAME_LIMIT).map(|ch| {
        if ch.is_control() || matches!(ch, '\u{061c}' | '\u{200e}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{206f}') { ' ' } else { ch }
    }).collect();
    if chars.next().is_some() { result.push('…'); }
    if result.trim().is_empty() { fallback.to_owned() } else { result }
}

#[cfg(test)]
mod tests;
