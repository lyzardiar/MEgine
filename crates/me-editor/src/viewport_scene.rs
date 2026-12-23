//! Build the independent Scene, Preview and Game viewport extractions.

use crate::compositor::ViewportOverlayConfig;
use crate::game_input::{self, viewport_dimensions};
use crate::mesh_inspector::resolve_mesh_meta;
use crate::state::{EditorState, PreviewMode};
use crate::{gizmo_drag, viewport_tabs};
use me_app::App;
use me_base::{Quat, Vec3, Vec4};
use me_ecs::WorldTransform;
use me_render::{AuthoritativeScene, Camera3D, DirectionalLight, ExtractedScene, MeshRenderer, PointLight, RenderPipelineAsset, builtin_mesh_aabb};
use me_ui::PaintOutput;

pub(crate) fn overlay_cfg(app: &App, state: &EditorState) -> ViewportOverlayConfig {
    let sel = state.selected.filter(|e| app.world.get_entity(*e).is_ok());
    let sample = crate::timeline_panel::preview::pose(state, app).filter(|(p, _)| sel == Some(p.owner)).map(|(p, tr)| {
        let local = WorldTransform::from_affine(tr.to_affine()).to_mat4();
        let parent = app.world.get::<me_ecs::ParentEntity>(p.owner).and_then(|parent| app.world.get::<WorldTransform>(parent.0));
        WorldTransform { matrix: parent.map_or(local, |wt| wt.to_mat4() * local).to_cols_array() }
    });
    let selected_transform = sample.as_ref().or_else(|| app.world.get::<WorldTransform>(sel?));
    let gizmo_origin = sel.filter(|&e| sample.is_none() && !crate::inspector_components::physics_3d::joint_tool::tool_active(state) && !crate::polygon_vertices::is_editing(state, app, e))
        .and_then(|e| gizmo_drag::gizmo_origin_for(state, app, e));
    let gizmo_rotation = sel.map(|e| state.gizmo_basis_rotation(app, e)).unwrap_or(Quat::IDENTITY);
    let selection_model = sel
        .filter(|e| app.world.get::<MeshRenderer>(*e).is_some())
        .and(selected_transform)
        .map(|wt| wt.to_mat4());
    let selection_aabb = sel.and_then(|e| {
        let mr = app.world.get::<MeshRenderer>(e)?;
        let Some(meta) = state.mesh_registry_snapshot.iter().find(|m| m.mesh_id == mr.mesh_id) else { return Some(builtin_mesh_aabb(mr.mesh_id)); };
        if let Some((center, size)) = crate::inspector_skinned_3d::posed_bounds(app, state, e, meta, me_base::Mat4::IDENTITY) {
            return Some(((center - size * 0.5).to_array(), (center + size * 0.5).to_array()));
        }
        Some((meta.aabb_min, meta.aabb_max))
    });
    let point_light_gizmo = sel.and_then(|e| {
        let pl = app.world.get::<PointLight>(e)?;
        let wt = selected_transform?;
        Some((wt.translation(), pl.range))
    });
    let dir_light_gizmo = sel.and_then(|e| {
        let _dl = app.world.get::<DirectionalLight>(e)?;
        let wt = selected_transform?;
        let dir = (wt.to_mat4() * Vec4::new(0.0, 0.0, -1.0, 0.0)).truncate();
        Some((wt.translation(), dir))
    });
    let camera_frustum = sel.and_then(|e| {
        let cam = app.world.get::<Camera3D>(e)?;
        let wt = selected_transform?;
        Some((wt.to_mat4(), cam.fov_y_degrees, 16.0 / 9.0))
    });
    let extracted = AuthoritativeScene::get(&app.world);
    let camera_frame = if sel.is_some() && sel == extracted.active_camera {
        extracted.pixel_perfect_world_frame(game_input::game_viewport_metrics(&app.world).texture_limit)
    } else { None };
    let (cam_pos, _) = state.scene_camera_pose();
    let gizmo_scale = gizmo_origin
        .map(|o| gizmo_drag::gizmo_scale_at(state, o))
        .unwrap_or_else(|| gizmo_drag::gizmo_scale(state));
    let (navmesh_gizmo, mut nav_agent_gizmo) = crate::nav_actions::overlays(app, state);
    if let Some(gizmo) = nav_agent_gizmo.as_mut() && gizmo.path.as_ref().is_some_and(|path| !path.result.link_spans.is_empty()) { gizmo.path = None; }
    ViewportOverlayConfig {
        navmesh_gizmo,
        nav_agent_gizmo,
        show_grid: state.show_grid && !state.scene_is_2d,
        show_gizmos: state.show_gizmos && !state.rect_tool,
        gizmo_mode: state.gizmo_mode,
        gizmo_origin,
        gizmo_rotation,
        gizmo_scale,
        active_axis: state.hovered_gizmo_axis,
        selection_model,
        selection_aabb,
        spot_light_gizmo: sel.filter(|_| !state.scene_is_2d).and_then(|entity| AuthoritativeScene::get(&app.world).spot_lights.iter().find(|spot| spot.entity == entity).cloned()),
        point_light_gizmo,
        dir_light_gizmo,
        camera_frustum,
        camera_frame,
        camera_pos: cam_pos,
        clip_pixels: None,
        physics_outlines: crate::inspector_components::physics_3d::scene_outlines(app, state),
        lod_reference: None,
    }
}

/// Build `ExtractedScene` for `Scene` (`view_id: 0`, independent editor camera + scene visibility)
/// vs `Game` (`view_id: 2`, `MainCamera`).
pub(crate) fn build_viewport_scene(app: &App, state: &EditorState, is_scene_view: bool, aspect: f32) -> ExtractedScene {
    let extracted = if is_scene_view { AuthoritativeScene::get(&app.world) } else { app.world.resource::<ExtractedScene>() };
    if !is_scene_view && extracted.active_camera.is_none() {
        return ExtractedScene {
            aspect,
            uses_runtime_display: extracted.uses_runtime_display,
            camera: me_render::ExtractedCamera {
                projection: me_render::CameraProjection::Orthographic,
                clear_flags: me_render::CameraClearFlags::SolidColor,
                clear_color: viewport_tabs::GAME_STAGE_COLOR,
                ..Default::default()
            },
            ..Default::default()
        };
    }
    let mut scene = extracted.clone();
    scene.aspect = aspect;
    if let Some(urp) = app.world.get_resource::<RenderPipelineAsset>() {
        scene.pipeline = *urp;
    }
    scene.env = me_render::SceneEnvironment {
        ambient_intensity: state.tools.ambient_intensity,
        ibl_intensity: state.tools.ibl_intensity,
        fog_enabled: state.tools.fog_enabled,
        fog_color: [state.tools.fog_color[0], state.tools.fog_color[1], state.tools.fog_color[2]],
        fog_density: state.tools.fog_density,
        exposure_ev: state.tools.exposure_ev,
        bloom_enabled: state.tools.bloom_enabled,
        bloom_intensity: state.tools.bloom_intensity,
        bloom_threshold: state.tools.bloom_threshold,
        ssao_enabled: state.tools.ssao_enabled,
        ssao_radius: state.tools.ssao_radius,
    };
    scene.draws.retain(|d| {
        if !EditorState::is_entity_active(app, d.entity) {
            return false;
        }
        if is_scene_view && state.hidden_entities.contains(&d.entity.to_bits()) {
            return false;
        }
        true
    });
    if is_scene_view {
        scene.debug_mode = app.world.resource::<ExtractedScene>().debug_mode;
        scene.sprites.retain(|sprite| !state.hidden_entities.contains(&sprite.entity.to_bits()));
        scene.sprite_shapes_2d.retain(|shape| !state.hidden_entities.contains(&shape.entity().to_bits()));
        for layer in &mut scene.tilemaps.layers {
            if state.hidden_entities.contains(&layer.entity.to_bits()) || layer.grid_entity.is_some_and(|grid| state.hidden_entities.contains(&grid.to_bits())) {
                layer.visible = false;
            }
        }
        scene.camera = state.build_scene_camera(aspect);
        scene.active_camera = None;
        if state.scene_is_2d {
            scene.camera.clear_flags = me_render::CameraClearFlags::SolidColor;
            scene.camera.clear_color = [0.15, 0.16, 0.18, 1.0];
        }
    } else {
        scene.debug_mode = me_render::DebugViewMode::Lit;
    }
    scene
}

/// Build the interactive 3D Preview scene (`view_id: 1`) for either `Mesh` or `Material` mode.
pub(crate) fn build_preview_scene(app: &App, state: &EditorState, aspect: f32) -> ExtractedScene {
    let instance = state.inspected_entity().and_then(|e| app.world.get::<MeshRenderer>(e).copied());
    let mr = crate::asset_db::material_inspector::preview(state).map(|material| MeshRenderer { mesh_id: instance.map_or(1, |m| m.mesh_id), ..material }).or(instance);
    let glb_focus = crate::inspector_skinned_3d::selected_model(state);
    let material = crate::inspector_skinned_3d::preview_mode(state) == PreviewMode::Material;
    let meta = if material {
        resolve_mesh_meta(state, 1)
    } else if let Some(path) = glb_focus {
        crate::inspector_skinned_3d::metadata(state, path)
    } else {
        resolve_mesh_meta(state, mr.map_or(1, |m| m.mesh_id))
    };
    let imported = glb_focus.and_then(|_| crate::inspector_skinned_3d::importer_palette(state));
    let palette = if material || meta.skin_vertex_stride == 0 { None }
        else if glb_focus.is_some() { imported.as_deref() }
        else { state.inspected_entity().and_then(|e| crate::inspector_skinned_3d::instance_palette(app, state, e, &meta)) };
    let posed = meta.skin_bounds.as_ref().and_then(|bounds| bounds.transformed(me_base::Mat4::IDENTITY, palette?));
    let (center, radius) = posed.map_or((Vec3::from_array(meta.sphere_center), meta.sphere_radius), |(center, size)| (center, size.length() * 0.5));
    let mut scene = ExtractedScene::interactive_preview(
        meta.mesh_id,
        if glb_focus.is_some() { crate::inspector_skinned_3d::material_preview(state) } else { mr },
        state.preview_yaw,
        state.preview_pitch,
        state.preview_zoom,
        radius,
        center,
        state.preview_debug,
        aspect,
    );
    if meta.mesh_id == me_scene::skinning_3d::UNRESOLVED_MESH || meta.vertex_count == 0 { scene.draws.clear(); }
    else if let Some(palette) = palette { scene.set_preview_skin_palette(palette); }
    scene
}

pub(crate) type ViewportSceneSlot = Option<(ExtractedScene, u32, u32)>;

/// Assemble all live viewport scenes (`Scene` `0`, `Preview` `1`, `Game` `2`) present in `paint.viewports`!
pub(crate) fn collect_active_views(
    app: &mut App,
    state: &EditorState,
    paint: &PaintOutput,
) -> (ViewportSceneSlot, ViewportSceneSlot, ViewportSceneSlot) {
    let vp0 = paint.viewports.iter().find(|v| v.view_id == 0);
    let vp1 = paint.viewports.iter().find(|v| v.view_id == 1);
    let vp2 = paint.viewports.iter().find(|v| v.view_id == 2);

    let s2 = vp2.and_then(|slot| game_input::sync_game_view(app, state, slot.rect).0);
    if vp2.is_none() && let Some(s) = vp0 {
        let sa = (s.rect.width.max(1.0)) / (s.rect.height.max(1.0));
        app.world.resource_mut::<ExtractedScene>().aspect = sa;
    }

    let s0 = vp0.map(|s| {
        let size = [s.rect.width, s.rect.height];
        let target = viewport_dimensions(&app.world, size);
        let [w, h] = [0, 1].map(|axis| if size[axis].is_finite() && size[axis] >= 1.0 { target[axis] } else { 0 });
        (build_viewport_scene(app, state, true, s.rect.width / s.rect.height.max(1.0)), w, h)
    });
    let s1 = vp1.map(|s| {
        let w = (s.rect.width.round() as u32).max(64);
        let h = (s.rect.height.round() as u32).max(64);
        (build_preview_scene(app, state, w as f32 / h as f32), w, h)
    });
    (s0, s1, s2)
}
