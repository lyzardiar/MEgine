use std::collections::HashMap;

use me_app::App;
use me_ecs::{Entity, LocalTransform, World};
use me_scene::{CanvasComponentEdit, SceneOp, TransactionBatch, TransactionLog};

use crate::state::{EditorState, euler_deg_to_quat, quat_to_euler_deg};

const LABEL: &str = "Keep Play Changes";

pub(super) enum Edit {
    Property(SceneOp, u64),
    Transform { entity: u64, before: LocalTransform, after: LocalTransform },
}

pub(super) fn capture(world: &World, ops: &[SceneOp], authored: &HashMap<u64, u64>) -> Vec<Edit> {
    let mut transforms = HashMap::new();
    ops.iter().filter_map(|op| {
        let bits = match op {
            SceneOp::SetTransform { entity_bits, translation, rotation, scale } => {
                if !authored.contains_key(entity_bits) { return None; }
                let before = transforms.get(entity_bits).copied().or_else(|| world.get::<LocalTransform>(Entity::try_from_bits(*entity_bits)?).copied())?;
                let after = LocalTransform { translation: *translation, rotation: *rotation, scale: *scale, ..before };
                transforms.insert(*entity_bits, after);
                return Some(Edit::Transform { entity: *entity_bits, before, after });
            }
            SceneOp::SetName { entity_bits, .. } | SceneOp::SetSceneLayer { entity_bits, .. } | SceneOp::SetMeshColor { entity_bits, .. }
            | SceneOp::SetLight3D { entity_bits, .. } | SceneOp::SetPrefabField { entity_bits, .. } => *entity_bits,
            SceneOp::SetCanvasComponent { entity_bits, component } if matches!(component.as_ref(),
                CanvasComponentEdit::Active(_) | CanvasComponentEdit::Static(_) | CanvasComponentEdit::Tag(_) | CanvasComponentEdit::Layer(_)) => *entity_bits,
            _ => return None,
        };
        authored.contains_key(&bits).then(|| Edit::Property(op.clone(), bits))
    }).collect()
}

pub(super) fn apply(state: &mut EditorState, app: &mut App, edits: Vec<(u64, Vec<Edit>)>, runtime: &TransactionLog, ids: &HashMap<u64, Entity>) {
    let active: std::collections::HashSet<_> = runtime.undo_labels().into_iter().map(|(id, _)| id).collect();
    // A prefix evicted from the runtime undo buffer remains applied. Divergent redo entries are removed at commit.
    let oldest_retained = active.iter().copied().chain(runtime.redo_labels().into_iter().map(|(id, _)| id)).min();
    let mut ops = Vec::new();
    let mut transforms = HashMap::new();
    let mut skipped = 0;
    for (_, edits) in edits.into_iter().filter(|(id, _)| active.contains(id) || oldest_retained.is_some_and(|first| *id < first)) {
        for edit in edits {
            match edit {
                Edit::Property(mut op, bits) => {
                    let Some(&entity) = ids.get(&bits) else { continue; };
                    let missing = match &op {
                        SceneOp::SetLight3D { value, .. } => value.current(&app.world, entity).is_none(),
                        SceneOp::SetMeshColor { .. } => app.world.get::<me_render::MeshRenderer>(entity).is_none(),
                        SceneOp::SetPrefabField { field_key, .. } => !field_key.parse().is_ok_and(|key|
                            me_scene::transaction::read_live_prefab_field(&mut app.world, entity, &key).is_ok_and(|value| value.is_some())),
                        _ => false,
                    };
                    if missing { skipped += 1; continue; }
                    let entity_bits = match &mut op {
                        SceneOp::SetName { entity_bits, .. } | SceneOp::SetSceneLayer { entity_bits, .. }
                        | SceneOp::SetMeshColor { entity_bits, .. } | SceneOp::SetLight3D { entity_bits, .. }
                        | SceneOp::SetCanvasComponent { entity_bits, .. } | SceneOp::SetPrefabField { entity_bits, .. } => entity_bits,
                        _ => unreachable!("captured property"),
                    };
                    *entity_bits = entity.to_bits();
                    ops.push(op);
                }
                Edit::Transform { entity, before, after } => {
                    let Some(&entity) = ids.get(&entity) else { continue; };
                    let Some(original) = app.world.get::<LocalTransform>(entity) else { continue; };
                    let local = transforms.entry(entity).or_insert(*original);
                    let previous = *local;
                    copy_edited_axes(&mut local.translation, before.translation, after.translation);
                    copy_edited_axes(&mut local.scale, before.scale, after.scale);
                    if before.rotation != after.rotation {
                        let mut angles = quat_to_euler_deg(local.rotation);
                        let before = quat_to_euler_deg(before.rotation);
                        let after = quat_to_euler_deg(after.rotation);
                        for i in 0..3 {
                            let delta = (after[i] - before[i] + 180.0).rem_euclid(360.0) - 180.0;
                            if delta.abs() > 0.001 { angles[i] = after[i]; }
                        }
                        local.rotation = euler_deg_to_quat(angles);
                    }
                    if *local != previous {
                        ops.push(SceneOp::SetTransform { entity_bits: entity.to_bits(), translation: local.translation, rotation: local.rotation, scale: local.scale });
                    }
                }
            }
        }
    }
    if ops.is_empty() {
        state.status_message = "No supported Play edits to keep".into();
    } else if state.commit_tx(app, TransactionBatch { label: LABEL.into(), ops }).is_some() {
        state.status_message = if skipped == 0 { "Kept Play edits. Undo to restore pre-Play values.".into() }
            else { format!("Kept Play edits. Skipped {skipped} edits to runtime components. Undo to restore pre-Play values.") };
    } else {
        state.status_message = "Could not keep Play edits. See Console.".into();
    }
}

fn copy_edited_axes(target: &mut [f32; 3], before: [f32; 3], after: [f32; 3]) {
    for i in 0..3 {
        if before[i] != after[i] { target[i] = after[i]; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_scene::SceneName;

    #[test]
    fn keep_play_changes_preserves_authored_edits_only_and_undoes_as_one_entry() {
        let mut app = crate::build_editor_shell_app(true);
        app.world.insert_resource(TransactionLog::default());
        let mut state = EditorState::default();
        let original = app.world.spawn((SceneName("Before".into()), LocalTransform::IDENTITY)).id();
        state.enter_play_mode(&mut app);
        app.world.get_mut::<LocalTransform>(original).unwrap().translation[1] = 42.0;
        let temporary = app.world.spawn((SceneName("Temporary".into()), LocalTransform::IDENTITY)).id();
        state.commit_tx(&mut app, TransactionBatch { label: "Edit in Play".into(), ops: vec![
            SceneOp::SetName { entity_bits: original.to_bits(), name: "Kept".into() },
            SceneOp::SetName { entity_bits: temporary.to_bits(), name: "Still Temporary".into() },
            SceneOp::SetTransform { entity_bits: original.to_bits(), translation: [3.0, 42.0, 0.0], rotation: LocalTransform::IDENTITY.rotation, scale: [1.0; 3] },
        ] }).unwrap();
        state.exit_play_mode_keeping_changes(&mut app);
        let entity = app.world.query::<(Entity, &SceneName)>().iter(&app.world).find_map(|(entity, name)| (name.0 == "Kept").then_some(entity)).unwrap();
        assert_eq!(app.world.get::<LocalTransform>(entity).unwrap().translation, [3.0, 0.0, 0.0]);
        assert!(!app.world.query::<&SceneName>().iter(&app.world).any(|name| name.0 == "Still Temporary"));
        assert_eq!(state.undo(&mut app).as_deref(), Some(LABEL));
        assert_eq!(app.world.get::<SceneName>(entity).unwrap().0, "Before");
        assert_eq!(app.world.get::<LocalTransform>(entity).unwrap().translation, [0.0; 3]);
        assert_eq!(state.redo(&mut app).as_deref(), Some(LABEL));
        assert_eq!(app.world.get::<SceneName>(entity).unwrap().0, "Kept");
    }

    #[test]
    fn keep_play_changes_skips_prefab_fields_on_temporary_components() {
        use me_render::PointLight;
        use me_scene::prefab_diff::PrefabFieldValue;
        let mut app = crate::build_editor_shell_app(true);
        app.world.insert_resource(TransactionLog::default());
        let mut state = EditorState::default();
        let prefab = me_scene::PrefabAsset {
            schema_version: me_scene::SCENE_SCHEMA_VERSION, name: "Panel".into(),
            entities: vec![ron::from_str(r#"(stable_id:1,name:"Before",tag:"",translation:(0.0,0.0,0.0),rotation:(0.0,0.0,0.0,1.0),scale:(1.0,1.0,1.0))"#).unwrap()],
        };
        let source = me_scene::PrefabSourceRef { guid: None, path: "assets/Panel.prefab.ron".into() };
        let entity = me_scene::instantiate_linked_prefab(&mut app.world, &prefab, source, me_base::Vec3::ZERO).unwrap()[0];
        state.enter_play_mode(&mut app);
        app.world.entity_mut(entity).insert(PointLight::default());
        let entity_bits = entity.to_bits();
        state.commit_tx(&mut app, TransactionBatch { label: "Edit in Play".into(), ops: vec![
            SceneOp::SetPrefabField { entity_bits, field_key: "name".into(), value: Some(PrefabFieldValue::new(&"Kept").unwrap()) },
            SceneOp::SetPrefabField { entity_bits, field_key: "point_light.intensity".into(), value: Some(PrefabFieldValue::new(&2.0_f32).unwrap()) },
        ] }).unwrap();
        state.exit_play_mode_keeping_changes(&mut app);
        let kept = app.world.query::<(Entity, &SceneName)>().iter(&app.world).find_map(|(entity, name)| (name.0 == "Kept").then_some(entity)).unwrap();
        assert!(app.world.get::<PointLight>(kept).is_none());
        assert_eq!(state.undo(&mut app).as_deref(), Some(LABEL));
        assert_eq!(app.world.get::<SceneName>(kept).unwrap().0, "Before");
    }

    #[test]
    fn keep_play_changes_skips_missing_runtime_components_and_preserves_other_edits() {
        use me_render::{MeshRenderer, PointLight};
        use me_scene::transaction::Light3DEdit;
        let mut app = crate::build_editor_shell_app(true);
        app.world.insert_resource(TransactionLog::default());
        let mut state = EditorState::default();
        let original = app.world.spawn((SceneName("Before".into()), LocalTransform::IDENTITY)).id();
        let authored = app.world.spawn((SceneName("Authored light".into()), LocalTransform::IDENTITY, PointLight::default())).id();
        let initial_intensity = app.world.get::<PointLight>(authored).unwrap().intensity;
        state.enter_play_mode(&mut app);
        app.world.entity_mut(original).insert((PointLight::default(), MeshRenderer::default()));
        state.commit_tx(&mut app, TransactionBatch { label: "Edit in Play".into(), ops: vec![
            SceneOp::SetName { entity_bits: original.to_bits(), name: "Kept".into() },
            SceneOp::SetLight3D { entity_bits: original.to_bits(), value: Light3DEdit::PointIntensity(2.0) },
            SceneOp::SetMeshColor { entity_bits: original.to_bits(), base_color: [0.4, 0.3, 0.2, 1.0], metallic: None, roughness: None },
            SceneOp::SetLight3D { entity_bits: authored.to_bits(), value: Light3DEdit::PointIntensity(initial_intensity + 3.0) },
        ] }).unwrap();

        state.exit_play_mode_keeping_changes(&mut app);
        let mut names = app.world.query::<(Entity, &SceneName)>();
        let kept = names.iter(&app.world).find_map(|(entity, name)| (name.0 == "Kept").then_some(entity)).unwrap();
        let light = names.iter(&app.world).find_map(|(entity, name)| (name.0 == "Authored light").then_some(entity)).unwrap();
        assert!(app.world.get::<PointLight>(kept).is_none());
        assert!(app.world.get::<MeshRenderer>(kept).is_none());
        assert_eq!(app.world.get::<PointLight>(light).unwrap().intensity, initial_intensity + 3.0);
        assert_eq!(state.undo(&mut app).as_deref(), Some(LABEL));
        assert_eq!(app.world.get::<SceneName>(kept).unwrap().0, "Before");
        assert_eq!(app.world.get::<PointLight>(light).unwrap().intensity, initial_intensity);
    }
}
