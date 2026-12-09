use super::{surface::hierarchy_active, toggle, wrapped_label};
use crate::{nav_actions, state::EditorState, theme_ext::pk};
use me_app::App;
use me_ecs::WorldTransform;
use me_physics::{BodyKind, Collider3D, RigidBody3D};
use me_render::{MeshRenderer, SceneRenderer, ShadowCastingMode};
use me_scene::{NavMeshSurface3D, SceneName, SceneStatic};
use me_ui::{UiNodeId, UiTree};

pub(crate) fn refresh(app: &mut App, state: &mut EditorState, renderer: &SceneRenderer) {
    refresh_geometry(app, state, |id| renderer.cpu_mesh(id));
}

pub(crate) fn refresh_geometry<'a>(app: &mut App, state: &mut EditorState, cooked: impl Fn(u32) -> Option<&'a me_render::gizmo::PickMeshData>) {
    if state.nav.tab != super::Tab::Object || !state.dock.is_tab_active("ai_navigation") { return; }
    state.nav.object_geometry = state.selected.map(|entity| {
        let settings = nav_actions::surface(app, state).and_then(|owner| app.world.get::<NavMeshSurface3D>(owner)).map(|s| s.settings).unwrap_or_default();
        let sources = me_scene::collect_visible_nav_geometry_3d(&mut app.world, settings, cooked, |candidate| candidate == entity);
        (entity, sources.mesh_triangle_count, sources.collider_triangle_count)
    });
}

pub(super) fn build(tree: &mut UiTree, app: &App, state: &EditorState, body: UiNodeId, w: f32) {
    let width = w - 20.0;
    let Some(e) = state.selected.filter(|&e| app.world.get_entity(e).is_ok()) else {
        wrapped_label(tree, body, "NavObjEligibilityCard", "Select a scene object to inspect its navigation geometry", pk::MUTED, width);
        return;
    };
    let name = app.world.get::<SceneName>(e).map_or("Object", |name| name.0.as_str());
    wrapped_label(tree, body, "NavObjEligibilityCard", name, pk::HI, width);
    let is_static = app.world.get::<SceneStatic>(e).is_some_and(|flag| flag.0);
    toggle(tree, state, body, "NavObjStaticToggle", "Navigation Static", is_static, !state.is_playing);
    let active = hierarchy_active(&app.world, e);
    let rigid = app.world.get::<RigidBody3D>(e);
    let fixed = !rigid.is_some_and(|rigid| rigid.enabled && matches!(rigid.kind, BodyKind::Dynamic | BodyKind::KinematicPosition));
    for (id, passed, good, bad) in [
        ("NavObjHierarchy", active, "Hierarchy Active", "Excluded · Entity is inactive"),
        ("NavObjStatic", is_static, "Navigation Static", "Excluded · Not Static"),
        ("NavObjBody", fixed, "RigidBody 3D · fixed or absent", "Excluded · Non-fixed RigidBody3D overrides Static"),
    ] {
        wrapped_label(tree, body, id, if passed { good } else { bad }, if passed { pk::OK } else { pk::WARN }, width);
    }
    let finite = app.world.get::<WorldTransform>(e).is_some_and(|transform| transform.matrix.iter().all(|v| v.is_finite()));
    if !finite { wrapped_label(tree, body, "NavObjTransform", "Excluded · Missing or non-finite world transform", pk::ERR, width); }
    let eligible = active && is_static && fixed && finite;
    let source_settings = nav_actions::surface(app, state).and_then(|owner| app.world.get::<NavMeshSurface3D>(owner)).map(|s| s.settings).unwrap_or_default();
    let mesh = match app.world.get::<MeshRenderer>(e) {
        None => "MeshRenderer · absent",
        Some(mesh) if !mesh.enabled => "MeshRenderer · disabled",
        Some(mesh) if mesh.cast_shadows == ShadowCastingMode::ShadowsOnly => "MeshRenderer · excluded (ShadowsOnly)",
        Some(_) if eligible => "MeshRenderer · included when mesh data is available",
        Some(_) => "MeshRenderer · excluded by object eligibility",
    };
    let collider = match app.world.get::<Collider3D>(e) {
        None => "Collider3D · absent",
        Some(collider) if !collider.enabled => "Collider3D · disabled",
        Some(collider) if collider.is_sensor => "Collider3D · excluded (sensor)",
        Some(_) if !source_settings.include_static_colliders => "Collider3D · excluded by bake settings",
        Some(_) if eligible => "Collider3D · included when proxy geometry is valid",
        Some(_) => "Collider3D · excluded by object eligibility",
    };
    wrapped_label(tree, body, "NavObjMesh", mesh, pk::TEXT, width);
    wrapped_label(tree, body, "NavObjCollider", collider, pk::TEXT, width);
    if let Some((_, mesh, collider)) = state.nav.object_geometry.filter(|(owner, _, _)| *owner == e) {
        wrapped_label(tree, body, "NavObjSourceCount", &format!("{mesh} mesh triangles · {collider} collider proxy triangles"), pk::MUTED, width);
    }
}
