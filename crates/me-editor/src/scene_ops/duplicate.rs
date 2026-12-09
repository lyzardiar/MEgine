use crate::state::EditorState;
use me_app::App;
use me_ecs::{Entity, ParentEntity};
use me_scene::{SceneName, SceneOp, TransactionBatch};

pub(super) fn with_scene_records(state: &mut EditorState, app: &mut App, source: Entity) -> bool {
    let has_skinning = app.world.query::<&me_render::SkinnedMesh3D>().iter(&app.world).next().is_some();
    if !has_skinning && app.world.query::<&me_physics::ConstantForce2D>().iter(&app.world).next().is_none() { return false; }
    let Some(mut subtree) = me_scene::capture_scene_subtree(&mut app.world, source)
        .filter(|subtree| subtree.has_skinning_3d() || subtree.has_constant_force_2d()) else { return false; };
    let name = app.world.get::<SceneName>(source).map(|name| format!("{}_Copy", name.0)).unwrap_or_else(|| "Entity_Copy".into());
    subtree.rename_root(name);
    let parent = app.world.get::<ParentEntity>(source).map(|parent| parent.0);
    let label = if subtree.has_skinning_3d() { "Duplicate Skinned Mesh 3D" } else { "Duplicate Entity" };
    let ops = vec![SceneOp::PasteSubtree { subtree: Box::new(subtree), parent, root_offset: [1.2, 0.0, 0.0] }];
    if let Some(entity) = state.commit_tx(app, TransactionBatch { label: label.into(), ops }).and_then(|entities| entities.first().copied()) {
        state.select_entity(Some(entity), app);
    }
    true
}
