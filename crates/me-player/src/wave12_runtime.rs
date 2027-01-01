//! Wave 12 standalone player integration: BehaviorTreeRegistry3D project root binding
//! and initial Cloth3D / SoftBody3D DynamicMesh3D preview population on scene load.

use me_ecs::World;
use std::path::Path;

/// Bind the project root for `.mbt.ron` resolution and populate initial `Cloth3D` / `SoftBody3D`
/// preview meshes before the first physics step.
pub(crate) fn on_scene_loaded(world: &mut World, project: &Path) {
    if let Some(mut registry) = world.get_resource_mut::<me_scene::BehaviorTreeRegistry3D>() {
        registry.clear();
        registry.set_project_root(project.to_path_buf());
    } else {
        let mut registry = me_scene::BehaviorTreeRegistry3D::default();
        registry.set_project_root(project.to_path_buf());
        world.insert_resource(registry);
    }
    if !world.contains_resource::<me_ecs::HierarchyBuckets>() {
        world.insert_resource(me_ecs::HierarchyBuckets::default());
    }
    let _ = world.run_system_cached(me_ecs::propagate_transforms_system);
    me_scene::sync_cloth_softbody_preview(world);
}

#[cfg(test)]
mod tests {
    use super::*;
    use me_asset::{AssetMeta, ImporterKind};
    use me_physics::{Cloth3D, SoftBody3D};
    use me_render::DynamicMesh3D;
    use std::fs;

    const MIN_BT_RON: &str = r#"(
    schema_version: 1,
    name: "Guard",
    root: 0,
    nodes: [
        (id: 0, name: "Wait", kind: Wait(duration_secs: 0.5), children: []),
    ],
    default_blackboard: [],
)"#;

    #[test]
    fn on_scene_loaded_binds_bt_root_and_syncs_cloth_softbody_previews() {
        let stage = me_project::StagingDir::new(&std::env::temp_dir()).unwrap();
        let project = stage.path();
        let bt_rel = "assets/ai/Guard.mbt.ron";
        let bt_path = project.join(bt_rel);
        fs::create_dir_all(bt_path.parent().unwrap()).unwrap();
        fs::write(&bt_path, MIN_BT_RON).unwrap();
        let meta = AssetMeta::for_path(bt_rel, ImporterKind::BehaviorTree);
        let guid = meta.guid;
        meta.write(&bt_path).unwrap();

        let mut world = World::new();
        let cloth_entity = world.spawn(Cloth3D::default()).id();
        let soft_entity = world.spawn(SoftBody3D::default()).id();

        on_scene_loaded(&mut world, project);

        {
            let mut registry = world.resource_mut::<me_scene::BehaviorTreeRegistry3D>();
            assert!(registry.resolve_asset(Some(guid), "").is_some());
            assert!(registry.resolve_asset(None, bt_rel).is_some());
        }

        let cloth_mesh = world
            .get::<DynamicMesh3D>(cloth_entity)
            .expect("cloth preview mesh populated on scene load");
        assert!(!cloth_mesh.vertices.is_empty());
        assert!(!cloth_mesh.indices.is_empty());
        assert!(!cloth_mesh.use_world_space);

        let soft_mesh = world
            .get::<DynamicMesh3D>(soft_entity)
            .expect("soft body preview mesh populated on scene load");
        assert!(!soft_mesh.vertices.is_empty());
        assert!(!soft_mesh.indices.is_empty());
        assert!(!soft_mesh.use_world_space);
    }
}
