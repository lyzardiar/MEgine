//! Native Inspector component commands. The same transactions track live Prefab overrides.
use crate::{
    canvas_ops::edit_op,
    menu_engine::{MenuEntry, item_ex},
    state::{CompKind, EditorState},
};
use me_app::App;
use me_ecs::{Entity, LocalTransform};
use me_render::{Camera3D, CameraFollow2D, CameraProjection, CameraStack2D, DirectionalLight, MeshRenderer, PointLight, RuntimeEntityBinding, SpotLight};
use me_scene::{CameraTargetTexture, CanvasComponentEdit as Edit, MeshTextureRefs, SceneOp, TransactionBatch};
use std::path::PathBuf;

pub(crate) mod order;
pub(crate) mod paste_as_new;

#[cfg(test)]
mod tests;

mod owner;
pub(crate) use owner::{MenuOwner, bind_named_menu, command_is_item, current_owner, mark_header, mark_popup, menu_blocked, pointer_header_current, pointer_menu_current, reject_command, selection_changed, stale_component_menu};

#[derive(Clone, Debug)]
pub(crate) enum Clipboard {
    Camera(Camera3D),
    Mesh(Box<MeshClipboard>),
    Directional(DirectionalLight),
    Point(PointLight),
    Spot(SpotLight),
}

#[derive(Clone, Debug)]
pub(crate) struct MeshClipboard {
    kind: CompKind,
    mesh: MeshRenderer,
    binding: Option<me_scene::skinning_3d::StaticMesh3D>,
    textures: Option<MeshTextureRefs>,
    project: PathBuf,
    assets: PathBuf,
}

impl MeshClipboard {
    fn same_project(&self, state: &EditorState) -> bool {
        self.project == state.project_root && self.assets == state.assets_root
    }

    fn portable(&self) -> bool {
        self.mesh.albedo_tex != me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO
            && me_scene::MaterialMap::ALL.into_iter().all(|map| {
                map.layer(&self.mesh) == 0 || self.textures.as_ref().and_then(|refs| refs.get_map(map)).is_some()
            })
    }

    // GPU layers are local to the source project. Let the destination resolve its own layers.
    fn material(&self, state: &EditorState) -> Result<MeshRenderer, &'static str> {
        if self.same_project(state) { return Ok(self.mesh); }
        if !self.portable() { return Err("Copied texture slots have no portable asset reference"); }
        let mut mesh = self.mesh;
        for map in me_scene::MaterialMap::ALL { map.set(&mut mesh, 0); }
        Ok(mesh)
    }
}

pub(crate) fn handles(kind: CompKind) -> bool {
    matches!(kind, CompKind::Transform | CompKind::Camera | CompKind::MeshFilter | CompKind::MeshRenderer
        | CompKind::Material | CompKind::DirectionalLight | CompKind::PointLight | CompKind::SpotLight)
}

pub(crate) fn set_context(state: &mut EditorState, kind: CompKind) {
    state.context_comp = Some(kind);
    state.context_anchor_id.clear();
    state.submenu_id = None;
    state.menu_navigation.reset();
    super::folds::begin_menu(state);
    state.inspector_order.begin_menu();
    state.component_menu_owner = if state.inspected_entities().len() > 1 { MenuOwner::shared_component(state, kind) }
        else { state.inspected_entity().map(|entity| MenuOwner::component(entity, kind)) };
}

pub(crate) fn can_paste(state: &EditorState, kind: CompKind) -> bool {
    if state.inspected_entities().len() > 1 && state.copied_multi_component.is_none() { return false; }
    match (kind, state.copied_component.as_ref()) {
        (CompKind::Transform, _) => state.copied_transform.is_some(),
        (CompKind::Camera, Some(Clipboard::Camera(_)))
        | (CompKind::DirectionalLight, Some(Clipboard::Directional(_)))
        | (CompKind::PointLight, Some(Clipboard::Point(_)))
        | (CompKind::SpotLight, Some(Clipboard::Spot(_))) => true,
        (target, Some(Clipboard::Mesh(source))) => source.kind == target
            && (target != CompKind::Material || source.material(state).is_ok()),
        _ => false,
    }
}

pub(crate) fn edit_lock(state: &EditorState, entity: Entity) -> &'static str {
    if state.is_playing || state.is_paused || state.script_debug.paused.is_some() { "Read-only while playing" }
    else if state.locked_entities.contains(&entity.to_bits()) { "GameObject is locked" }
    else { "" }
}

pub(crate) fn blocked(state: &EditorState, app: &App, entity: Entity) -> &'static str {
    let reason = edit_lock(state, entity);
    if !reason.is_empty() { reason }
    else if app.world.get::<LocalTransform>(entity).is_none() { "Select a GameObject" }
    else { "" }
}

pub(crate) fn add_reason(state: &EditorState, app: &App, entity: Entity, kind: &str) -> &'static str {
    let reason = blocked(state, app, entity);
    if !reason.is_empty() { return reason; }
    match kind {
        "mesh" if app.world.get::<MeshRenderer>(entity).is_some() => "Already added",
        "camera" if app.world.get::<Camera3D>(entity).is_some() => "Already added",
        "dir_light" if app.world.get::<DirectionalLight>(entity).is_some() => "Already added",
        "point_light" | "light" if app.world.get::<PointLight>(entity).is_some() => "Already added",
        "timeline" if app.world.get::<me_anim::TimelinePlayer>(entity).is_some() => "Already added",
        "animator" if app.world.get::<me_anim::AnimatorController>(entity).is_some() => "Already added",
        "animation_player_2d" if app.world.get::<me_scene::animation_2d::AnimationPlayer2D>(entity).is_some() => "Already added",
        "spot_light" if app.world.get::<me_render::SpotLight>(entity).is_some() => "Already added",
        "spot_light" | "point_light" | "light" | "dir_light" if app.world.get::<DirectionalLight>(entity).is_some()
            || app.world.get::<PointLight>(entity).is_some() || app.world.get::<me_render::SpotLight>(entity).is_some() => "Already has a light",
        _ => "",
    }
}

pub(crate) fn entry(state: &EditorState, app: &App, target: Option<Entity>, kind: &str, id: &str, icon: char, title: &str) -> MenuEntry {
    let reason = target.map_or("Select a GameObject", |entity| add_reason(state, app, entity, kind));
    item_ex(id, Some(icon), title, reason, reason.is_empty(), false)
}

pub(crate) fn add(state: &mut EditorState, app: &mut App, entity: Entity, kind: &str) -> bool {
    let (edit, label) = match kind {
        "mesh" => (Edit::MeshRenderer(Some(Default::default()), None, None), "Add Mesh Filter + Mesh Renderer"),
        "camera" => (Edit::Camera(Some(Camera3D { active: false, ..Default::default() })), "Add Camera"),
        "dir_light" => (Edit::DirectionalLight(Some(Default::default())), "Add Directional Light"),
        "spot_light" => (Edit::SpotLight(Some(Default::default())), "Add Spot Light"),
        "point_light" | "light" => (Edit::PointLight(Some(Default::default())), "Add Point Light"),
        _ => return false,
    };
    let reason = add_reason(state, app, entity, kind);
    if !reason.is_empty() { state.log("WARN", reason); return true; }
    crate::canvas_ops::edit_components(state, app, entity, label, [edit]);
    true
}

pub(crate) fn remove_reason(state: &EditorState, app: &App, entity: Entity, kind: CompKind) -> &'static str {
    match kind {
        CompKind::MeshFilter => "Use Remove Mesh Filter + Mesh Renderer on the renderer",
        CompKind::MeshRenderer if app.world.get::<me_render::SkinnedMesh3D>(entity).is_some() => "Skinned Mesh requires a renderer",
        CompKind::Camera => crate::inspector_camera_follow_2d::actions::camera_remove_reason(state, app, kind),
        _ => "",
    }
}

fn stack_links(app: &mut App, camera: Entity) -> Vec<(Entity, CameraStack2D)> {
    let id = me_scene::scene_record_id(&app.world, camera).unwrap_or_else(|| camera.to_bits());
    let mut edits: Vec<_> = app.world.query::<(Entity, &CameraStack2D)>().iter(&app.world).filter_map(|(base, stack)| {
        if base == camera { return None; }
        let matches = |row: &me_render::CameraStackOverlay2D| matches!(row.camera,
            RuntimeEntityBinding::Entity { entity, stable_id } if entity == camera && stable_id == id);
        if !stack.overlays.iter().any(matches) { return None; }
        let mut next = stack.clone();
        next.overlays.retain(|row| !matches(row));
        Some((base, next))
    }).collect();
    edits.sort_by_key(|(base, _)| base.to_bits());
    edits
}

fn camera_ops(state: &EditorState, app: &mut App, entity: Entity, action: &str) -> Result<Vec<SceneOp>, &'static str> {
    let current = *app.world.get::<Camera3D>(entity).ok_or("Missing Camera")?;
    let entity_bits = entity.to_bits();
    let base = app.world.get::<CameraStack2D>(entity).is_some();
    if action == "CompCtx_Remove" {
        let mut ops = Vec::new();
        for (owner, stack) in stack_links(app, entity) {
            if !blocked(state, app, owner).is_empty() {
                return Err("A camera stack using this camera is locked. Unlock it first.");
            }
            ops.push(SceneOp::SetCameraStack2D { entity_bits: owner.to_bits(), stack: Some(stack) });
        }
        if base { ops.push(SceneOp::SetCameraStack2D { entity_bits, stack: None }); }
        if app.world.get::<CameraTargetTexture>(entity).is_some() {
            ops.push(edit_op(entity, Edit::CameraTargetTexture(None)));
        }
        ops.push(SceneOp::RemoveCamera3D { entity_bits });
        return Ok(ops);
    }
    // Keep the routing components on the destination. A settings paste cannot detach a stack.
    let overlay = crate::inspector_camera_stack_2d::overlay_in_use(&app.world, entity);
    let constrained = base || overlay || app.world.get::<CameraFollow2D>(entity).is_some()
        || app.world.get::<me_render::VirtualCameraRig2D>(entity).is_some();
    let next = if action == "CompCtx_Paste" {
        let Some(Clipboard::Camera(camera)) = state.copied_component.clone() else { return Err("Copy a Camera first"); };
        if constrained && camera.projection != CameraProjection::Orthographic
            || overlay && (!camera.active || camera.pixel_perfect_2d.is_some())
            || base && state.inspected_entities().len() > 1 && !camera.active {
            return Err("Copied settings conflict with this 2D camera's projection or overlay role");
        }
        if constrained && !crate::inspector_camera_stack_2d::valid_orthographic_clip(&camera) {
            return Err("Copied Camera has an invalid orthographic size or clip range for this 2D camera");
        }
        camera
    } else {
        let mut camera = Camera3D { active: current.active, ..Default::default() };
        if constrained { camera.projection = CameraProjection::Orthographic; }
        camera
    };
    Ok(vec![edit_op(entity, Edit::Camera(Some(next)))])
}

fn copy(state: &mut EditorState, app: &App, entity: Entity, kind: CompKind) {
    paste_as_new::record_copy(state, app, entity, kind);
    let world = &app.world;
    if kind == CompKind::Material && world.get::<MeshRenderer>(entity).is_some_and(|m| m.albedo_tex == me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO) {
        state.copied_multi_component = None;
        state.log("WARN", "This base map belongs to its model. Assign a Project texture or choose None before copying the material.");
        return;
    }
    if kind == CompKind::Transform {
        state.copied_transform = world.get::<LocalTransform>(entity).copied();
    } else {
        state.copied_component = match kind {
            CompKind::Camera => world.get::<Camera3D>(entity).copied().map(Clipboard::Camera),
            CompKind::DirectionalLight => world.get::<DirectionalLight>(entity).copied().map(Clipboard::Directional),
            CompKind::PointLight => world.get::<PointLight>(entity).copied().map(Clipboard::Point),
            CompKind::SpotLight => world.get::<SpotLight>(entity).copied().map(Clipboard::Spot),
            _ => world.get::<MeshRenderer>(entity).copied().and_then(|mut mesh| {
                let binding = world.get::<me_scene::skinning_3d::StaticMesh3D>(entity).cloned();
                if kind == CompKind::MeshFilter && (world.get::<me_render::SkinnedMesh3D>(entity).is_some()
                    || (mesh.mesh_id >= 6 && binding.is_none())) { return None; }
                if binding.is_some() { mesh.mesh_id = me_scene::skinning_3d::UNRESOLVED_MESH; }
                let textures = world.get::<MeshTextureRefs>(entity).filter(|refs| !refs.is_empty()).cloned();
                Some(Clipboard::Mesh(Box::new(MeshClipboard {
                    kind, mesh, binding, textures, project: state.project_root.clone(), assets: state.assets_root.clone(),
                })))
            }),
        };
    }
    if can_paste(state, kind) { state.log("INFO", format!("Copied {} values", kind.label())); }
    else if kind == CompKind::MeshFilter {
        state.copied_multi_component = None;
        state.log("WARN", "Only built-in and static model filters can be copied");
    }
}

fn edits(state: &EditorState, app: &mut App, entity: Entity, kind: CompKind, action: &str) -> Result<Vec<SceneOp>, &'static str> {
    let remove = action == "CompCtx_Remove";
    let paste = action == "CompCtx_Paste";
    if remove {
        let reason = remove_reason(state, app, entity, kind);
        if !reason.is_empty() { return Err(reason); }
    }
    let copied = state.copied_component.as_ref().filter(|_| paste);
    let edit = match kind {
        CompKind::Camera => return camera_ops(state, app, entity, action),
        CompKind::DirectionalLight => {
            app.world.get::<DirectionalLight>(entity).ok_or("Missing Directional Light")?;
            let value = if let Some(Clipboard::Directional(light)) = copied { *light } else { Default::default() };
            Edit::DirectionalLight((!remove).then_some(value))
        }
        CompKind::PointLight => {
            app.world.get::<PointLight>(entity).ok_or("Missing Point Light")?;
            let value = if let Some(Clipboard::Point(light)) = copied { *light } else { Default::default() };
            Edit::PointLight((!remove).then_some(value))
        }
        CompKind::SpotLight => {
            app.world.get::<SpotLight>(entity).ok_or("Missing Spot Light")?;
            let value = if let Some(Clipboard::Spot(light)) = copied { light.normalized() } else { Default::default() };
            Edit::SpotLight((!remove).then_some(value))
        }
        CompKind::MeshFilter | CompKind::MeshRenderer | CompKind::Material => {
            let current = app.world.get::<MeshRenderer>(entity).ok_or("Missing Mesh Renderer")?;
            if kind == CompKind::Material {
                if remove { return Err("Material is part of Mesh Renderer"); }
                let (material, textures) = if let Some(Clipboard::Mesh(source)) = copied {
                    (source.material(state)?, source.textures.clone())
                } else {
                    let mut reset = MeshRenderer::default();
                    if current.albedo_tex == me_render::pbr_pipeline::MODEL_SOURCE_ALBEDO {
                        reset.albedo_tex = current.albedo_tex;
                    }
                    (reset, None)
                };
                return Ok(vec![SceneOp::SetMeshMaterial { entity_bits: entity.to_bits(), material: Box::new(material), textures }]);
            }
            let source = if let Some(Clipboard::Mesh(value)) = copied { Some(value) } else { None };
            if kind == CompKind::MeshFilter {
                if app.world.get::<me_render::SkinnedMesh3D>(entity).is_some() { return Err("Change the skinned mesh source instead"); }
                let (mesh_id, binding) = source.map_or((MeshRenderer::default().mesh_id, None), |s| (s.mesh.mesh_id, s.binding.clone()));
                Edit::MeshFilter { mesh_id, binding }
            } else if remove {
                Edit::MeshRenderer(None, None, None)
            } else {
                Edit::mesh_renderer_flags(&source.map(|s| s.mesh).unwrap_or_default())
            }
        }
        _ => return Err("Unsupported component"),
    };
    Ok(vec![edit_op(entity, edit)])
}

pub(super) fn context(state: &mut EditorState, app: &mut App, entity: Entity, action: &str) -> bool {
    if !matches!(action, "CompCtx_Reset" | "CompCtx_Remove" | "CompCtx_Copy" | "CompCtx_Paste") { return false; }
    let Some(kind) = state.context_comp.filter(|kind| handles(*kind)) else { return false; };
    if action == "CompCtx_Copy" { copy(state, app, entity, kind); return true; }
    if action == "CompCtx_Paste" && !can_paste(state, kind) { return true; }
    if kind == CompKind::Transform {
        let reason = blocked(state, app, entity);
        if !reason.is_empty() { state.log("WARN", reason); return true; }
        if action == "CompCtx_Reset" { state.edit_transform(app, entity, |t| *t = LocalTransform::IDENTITY, "reset_transform"); }
        if action == "CompCtx_Paste" && let Some(value) = state.copied_transform {
            state.edit_transform(app, entity, |t| *t = value, "paste_transform");
        }
        return true;
    }
    let targets = state.inspected_entities();
    let mut ops = Vec::with_capacity(targets.len());
    for &target in targets {
        let reason = blocked(state, app, target);
        if !reason.is_empty() { state.log("WARN", reason); return true; }
        match edits(state, app, target, kind, action) {
            Ok(edits) => ops.extend(edits),
            Err(reason) => { state.log("WARN", reason); return true; }
        }
    }
    let verb = match action { "CompCtx_Reset" => "Reset", "CompCtx_Paste" => "Paste", _ => "Remove" };
    let label = format!("{verb} {}", kind.label());
    if state.commit_tx(app, TransactionBatch { label, ops }).is_some() && kind == CompKind::Camera {
        for &target in state.inspected_entities() { super::camera::clear_pixel_cache(app, target); }
    }
    true
}
