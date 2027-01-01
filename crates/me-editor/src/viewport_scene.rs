//! Build the independent Scene, Preview and Game viewport extractions.

use crate::compositor::ViewportOverlayConfig;
use crate::game_input::{self, viewport_dimensions};
use crate::mesh_inspector::resolve_mesh_meta;
use crate::state::{EditorState, PreviewMode};
use crate::{gizmo_drag, viewport_tabs};
use me_app::App;
use me_base::{Quat, Vec3, Vec4};
use me_ecs::{Entity, ParentEntity, SceneActive, WorldTransform};
use me_render::{AuthoritativeScene, DirectionalLight, ExtractedScene, ExtractedSpotLight, MeshRenderer, PointLight, RenderPipelineAsset, SpotLight};
use me_ui::PaintOutput;

mod camera_guides;
pub(crate) mod gizmo_types;
#[cfg(test)]
mod light_guide_tests;

pub(crate) fn overlay_cfg(app: &App, state: &EditorState) -> ViewportOverlayConfig {
    let sel = state.selected.filter(|&e| state.scene_pickable(e) && EditorState::is_entity_active(app, e));
    let sample = crate::timeline_panel::preview::pose(state, app).filter(|(p, _)| sel == Some(p.owner)).map(|(p, tr)| {
        let local = WorldTransform::from_affine(tr.to_affine()).to_mat4();
        let parent = app.world.get::<me_ecs::ParentEntity>(p.owner).and_then(|parent| app.world.get::<WorldTransform>(parent.0));
        WorldTransform { matrix: parent.map_or(local, |wt| wt.to_mat4() * local).to_cols_array() }
    });
    let selected_transform = sample.as_ref().or_else(|| app.world.get::<WorldTransform>(sel?));
    let gizmo_origin = sel.filter(|&e| sample.is_none() && gizmo_drag::handles_visible(state, app, e)
        && !gizmo_drag::uses_batch_move_2d(state))
        .and_then(|e| gizmo_drag::gizmo_origin_for(state, app, e));
    let gizmo_rotation = sel.map(|e| gizmo_drag::handle_basis(state, app, e)).unwrap_or(Quat::IDENTITY);
    let active = sel.filter(|&e| app.world.get::<MeshRenderer>(e).is_some_and(|mesh| mesh.enabled))
        .and_then(|e| crate::scene_camera::bounds::outline(state, app, e, selected_transform?));
    let other_selections = if state.selected_entities().len() > 1 && state.show_gizmos && !state.rect_tool {
        state.selected_entities().iter().copied().filter(|&e| Some(e) != sel && state.scene_pickable(e) && EditorState::is_entity_active(app, e))
            .filter_map(|e| crate::scene_camera::bounds::outline(state, app, e, app.world.get::<WorldTransform>(e)?)).collect()
    } else { Default::default() };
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
    let spot_light_gizmo = sel.filter(|_| !state.scene_is_2d).and_then(|entity| {
        let spot = app.world.get::<SpotLight>(entity)?;
        let world = selected_transform?;
        ExtractedSpotLight::from_world_transform(entity, *spot, world)
    });
    let camera_guides::Guides { frustum: camera_frustum, outline: camera_frame } = camera_guides::build(app, state, sel);
    let (cam_pos, _) = state.scene_camera_pose();
    let gizmo_scale = gizmo_origin
        .map(|o| gizmo_drag::gizmo_scale_at(state, o))
        .unwrap_or_else(|| gizmo_drag::gizmo_scale(state));
    let (navmesh_gizmo, mut nav_agent_gizmo) = crate::nav_actions::overlays(app, state);
    if let Some(gizmo) = nav_agent_gizmo.as_mut() && gizmo.path.as_ref().is_some_and(|path| !path.result.link_spans.is_empty()) { gizmo.path = None; }
    let mut physics_outlines = crate::inspector_components::physics_3d::scene_outlines(app, state);
    let rig_outlines = crate::rig_3d::outlines(app, state);
    if !rig_outlines.is_empty() { physics_outlines = physics_outlines.iter().copied().chain(rig_outlines).collect(); }
    ViewportOverlayConfig {
        navmesh_gizmo,
        nav_agent_gizmo,
        show_grid: state.show_grid && !state.scene_is_2d,
        resolved_msaa_depth: false,
        show_gizmos: state.show_gizmos && !state.rect_tool,
        show_light_guides: state.scene_gizmo_types.lights_3d,
        gizmo_mode: state.gizmo_mode,
        planar_gizmo: state.scene_is_2d && state.multi_selected(),
        gizmo_origin,
        gizmo_rotation,
        gizmo_scale,
        active_axis: state.hovered_gizmo_axis,
        selection_model: active.map(|item| item.model),
        selection_aabb: active.map(|item| (item.min, item.max)),
        other_selections,
        spot_light_gizmo,
        point_light_gizmo,
        dir_light_gizmo,
        camera_frustum,
        camera_frame,
        script_lines: {
            let mut lines = Vec::new();
            if state.is_playing && state.show_gizmos && let Some(gizmos) = app.world.get_resource::<me_script::ScriptSceneGizmos>() {
                lines.extend(gizmos.lines().iter().map(|line| me_render::overlay::OverlayLine {
                    from: Vec3::from_array(line.from), to: Vec3::from_array(line.to), color: line.color,
                }));
            }
            crate::gizmo_wave7::append_lines(&mut lines, app, state, sel, selected_transform);
            crate::gizmo_wave12::append_lines(&mut lines, app, state, sel, selected_transform);
            crate::controls::terrain_brush::append_overlay_lines(&mut lines, app, state);
            lines.into()
        },
        camera_pos: cam_pos,
        clip_pixels: None,
        physics_outlines,
        lod_reference: None,
    }
}

/// A pointer action needs the Scene mesh submissions and pose, independent of Game's
/// interpolated camera. Avoid cloning UI, sprites, tilemaps and particle snapshots here.
pub(crate) fn build_mesh_pick_scene(app: &App, state: &EditorState, aspect: f32) -> ExtractedScene {
    let extracted = AuthoritativeScene::get(&app.world);
    let draws = extracted.draws.iter().cloned().filter(|draw| {
        EditorState::is_entity_active(app, draw.entity) && !state.hidden_entities.contains(&draw.entity.to_bits())
            && app.world.get::<MeshRenderer>(draw.entity).is_some_and(|mesh| mesh.enabled && mesh.mesh_id == draw.mesh_id)
    }).collect();
    let mut scene = ExtractedScene { aspect, camera: state.build_scene_camera(aspect), debug_mode: app.world.resource::<ExtractedScene>().debug_mode,
        draws, lod_groups: extracted.lod_groups.clone(), skin_matrices: extracted.skin_matrices.clone(), ..Default::default() };
    crate::rig_3d::apply_scene_preview(&mut scene, state, app);
    scene
}

pub(crate) fn authored_shadow_distance(app: &App) -> Option<f32> {
    app.world.get_resource::<ExtractedScene>()?;
    AuthoritativeScene::get(&app.world).dir_light?.shadow_distance
}

fn apply_preview_shadow_distance(state: &EditorState, scene: &mut ExtractedScene) {
    if let (Some(distance), Some(light)) = (crate::preview_lighting::shadow_distance_override(state), scene.dir_light.as_mut()) {
        light.shadow_distance = Some(distance);
    }
}

fn draw_is_active(app: &App, entity: Entity, last_parent: &mut Option<(Entity, bool)>) -> bool {
    let Ok(node) = app.world.get_entity(entity) else { return false };
    if node.get::<SceneActive>().is_some_and(|active| !active.0) { return false; }
    let Some(&ParentEntity(parent)) = node.get::<ParentEntity>() else { return true };
    if let Some((previous, active)) = *last_parent && previous == parent { return active; }
    let active = EditorState::is_entity_active(app, parent);
    *last_parent = Some((parent, active));
    active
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
    scene.env = crate::preview_lighting::viewport_environment(state);
    apply_preview_shadow_distance(state, &mut scene);
    // Both viewports can reuse an ancestor check for adjacent siblings within this snapshot.
    let mut last_parent = None;
    scene.draws.retain(|draw| draw_is_active(app, draw.entity, &mut last_parent) && (!is_scene_view || !state.hidden_entities.contains(&draw.entity.to_bits())));
    if is_scene_view {
        crate::rig_3d::apply_scene_preview(&mut scene, state, app);
        scene.debug_mode = app.world.resource::<ExtractedScene>().debug_mode;
        scene.sprites.retain(|sprite| !state.hidden_entities.contains(&sprite.entity.to_bits()));
        scene.sprite_shapes_2d.retain(|shape| !state.hidden_entities.contains(&shape.entity().to_bits()));
        scene.dynamic_meshes.retain(|m| !state.hidden_entities.contains(&m.entity.to_bits()));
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
    let mr = crate::asset_db::material_inspector::preview(state)
        .map(|material| MeshRenderer { mesh_id: instance.map_or(1, |m| m.mesh_id), ..material })
        .or(instance);
    let glb_focus = crate::inspector_skinned_3d::preview_model(state);
    let material = crate::inspector_skinned_3d::preview_mode(state) == PreviewMode::Material;
    let prim_id = if material { state.preview_primitive } else { 1 };
    let meta = if material {
        resolve_mesh_meta(state, prim_id).or_else(|| resolve_mesh_meta(state, 1))
    } else if let Some(path) = glb_focus {
        crate::inspector_skinned_3d::metadata(state, path)
    } else {
        mr.and_then(|mesh| resolve_mesh_meta(state, mesh.mesh_id))
    };
    let Some(meta) = meta.filter(|meta| meta.mesh_id != me_scene::skinning_3d::UNRESOLVED_MESH) else {
        return ExtractedScene { aspect, debug_mode: state.preview_debug, ..Default::default() };
    };
    let mesh_id = meta.mesh_id;
    let imported = glb_focus.and_then(|_| crate::inspector_skinned_3d::importer_palette(state));
    let palette = if material || meta.skin_vertex_stride == 0 { None }
        else if glb_focus.is_some() { imported.as_deref() }
        else { state.inspected_entity().and_then(|e| crate::inspector_skinned_3d::instance_palette(app, state, e, &meta)) };
    let posed = meta.skin_bounds.as_ref().and_then(|bounds| bounds.transformed(me_base::Mat4::IDENTITY, palette?));
    let (center, size) = posed.unwrap_or_else(|| (Vec3::from_array(meta.local_center()), Vec3::from_array(meta.local_size())));
    let sphere = (material && mesh_id == 1) || (meta.is_builtin && mesh_id == 1);
    let effective_mr = if glb_focus.is_some() {
        crate::inspector_skinned_3d::material_preview(state).or_else(|| crate::inspector_skinned_3d::preview_material(state, mesh_id))
    } else { mr };
    let mut scene = if material {
        let mut s = ExtractedScene::material_preview_with_options(
            effective_mr,
            me_render::MaterialPreviewOptions {
                mesh_id,
                light_preset: state.preview_light_preset,
                light_yaw: state.preview_light_yaw,
                light_pitch: state.preview_light_pitch,
                debug_mode: state.preview_debug,
                ibl_intensity: 0.85,
            },
            aspect,
        );
        let radius = if sphere { meta.sphere_radius } else { size.length() * 0.5 };
        let norm_scale = 0.58 * aspect.clamp(0.25, 1.0) / radius.max(0.05);
        s.draws[0].model = me_base::Mat4::from_scale(Vec3::splat(norm_scale))
            * me_base::Mat4::from_rotation_x(state.preview_pitch)
            * me_base::Mat4::from_rotation_y(state.preview_yaw)
            * me_base::Mat4::from_translation(-center);
        let dist = (2.25 * state.preview_zoom).clamp(0.9, 8.0);
        let eye = Vec3::new(0.0, 0.16, dist);
        s.camera.position = eye;
        s.camera.view = glam::camera::rh::view::look_at_mat4(eye, Vec3::ZERO, Vec3::Y);
        s
    } else {
        ExtractedScene::interactive_preview(
            mesh_id,
            effective_mr,
            state.preview_yaw,
            state.preview_pitch,
            state.preview_zoom,
            if sphere { meta.sphere_radius } else { size.length() * 0.5 },
            center,
            state.preview_debug,
            aspect,
        )
    };
    if !sphere { scene.fit_preview_bounds(size); }
    if let Some(entity) = state.inspected_entity() {
        let compiled_shader = if app.world.get::<me_scene::MeshSurfaceShaderRef>(entity).is_some() {
            crate::mesh_inspector::shader_props::resolve_program(app, state, entity)
        } else {
            None
        };
        if let Some(adv) = app.world.get::<me_render::AdvancedPbr3D>(entity) && let Some(draw) = scene.draws.first_mut() {
            let (cc, sc, sp) = adv.to_gpu_vecs();
            draw.clearcoat_aniso = cc;
            draw.subsurface_color = sc;
            draw.subsurface_params = sp;
        }
        if let Some(mpb) = app.world.get::<me_render::MaterialPropertyBlock>(entity) && let Some(draw) = scene.draws.first_mut() {
            mpb.apply_to_draw(draw);
            if let Some(prog) = compiled_shader.as_ref() {
                draw.custom_params = mpb.pack_custom_params(prog.default_custom_params(), prog.property_layout());
            }
        }
        if let Some(prog) = compiled_shader && scene.draws.first().is_some_and(|d| d.entity == Entity::PLACEHOLDER) {
            if let Some(mpb) = app.world.get::<me_render::MaterialPropertyBlock>(entity) {
                scene.property_blocks.insert(Entity::PLACEHOLDER, std::sync::Arc::new(mpb.clone()));
            }
            let mut map = std::collections::HashMap::new();
            map.insert(Entity::PLACEHOLDER, prog);
            scene.surface_shaders = Some(std::sync::Arc::new(map));
        }
    }
    if meta.vertex_count == 0 {
        scene.draws.clear();
    } else if glb_focus.is_some() && !material {
        crate::inspector_skinned_3d::apply_preview_model(state, &mut scene);
    } else if let Some(palette) = palette {
        scene.set_preview_skin_palette(palette);
    } else if !material
        && let Some(palette) = state.inspected_entity().filter(|&entity| app.world.get::<me_render::SkinnedMesh3D>(entity).is_some_and(|skin| skin.enabled))
            .and_then(|entity| app.world.get::<me_anim::SkinMatrices>(entity))
    {
        scene.set_preview_skin_palette(&palette.palette);
    }
    apply_preview_shadow_distance(state, &mut scene);
    scene
}

pub(crate) type ViewportSceneSlot = Option<(ExtractedScene, u32, u32)>;

/// Assemble all live viewport scenes (`Scene` `0`, `Preview` `1`, `Game` `2`) present in `paint.viewports`!
pub(crate) fn collect_active_views(
    app: &mut App,
    state: &EditorState,
    paint: &PaintOutput,
) -> (ViewportSceneSlot, ViewportSceneSlot, ViewportSceneSlot) {
    crate::legacy_animation::with_preview_pose(state, app, |app| collect_views(app, state, paint))
}

fn collect_views(app: &mut App, state: &EditorState, paint: &PaintOutput) -> (ViewportSceneSlot, ViewportSceneSlot, ViewportSceneSlot) {
    let vp0 = paint.viewports.iter().find(|v| v.view_id == 0);
    let vp1 = paint.viewports.iter().find(|v| v.view_id == 1);
    let vp2 = paint.viewports.iter().find(|v| v.view_id == 2);
    crate::inspector_skinned_3d::advance_preview(state, vp1.is_some());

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
        // The blit uses the rounded drawer size. The minimum texture extent must
        // not change the projection when a short Inspector shows a shallow preview.
        let [width, height] = [s.rect.width, s.rect.height].map(|side| side.round().max(2.0));
        let preview = build_preview_scene(app, state, width / height);
        (preview, (width as u32).max(64), (height as u32).max(64))
    });
    (s0, s1, s2)
}

#[cfg(test)]
#[test]
fn draw_activity_matches_editor_hierarchy() {
    use me_ecs::bevy_ecs::entity_disabling::Disabled;

    let mut app = App::new();
    let root = app.world.spawn(Disabled).id();
    let active = app.world.spawn(ParentEntity(root)).id();
    let inactive = app.world.spawn((ParentEntity(root), SceneActive(false))).id();
    let sibling = app.world.spawn(ParentEntity(root)).id();
    let missing = app.world.spawn_empty().id();
    let missing_child = app.world.spawn(ParentEntity(missing)).id();
    let _ = app.world.despawn(missing);
    let loop_a = app.world.spawn_empty().id();
    let loop_b = app.world.spawn(ParentEntity(loop_a)).id();
    app.world.entity_mut(loop_a).insert(ParentEntity(loop_b));

    let verify = |app: &App, expected: [bool; 8]| {
        let mut last_parent = None;
        let draws = [active, inactive, sibling, missing_child, missing, loop_a, loop_b, active];
        assert_eq!(draws.map(|entity| EditorState::is_entity_active(app, entity)), expected);
        assert_eq!(draws.map(|entity| draw_is_active(app, entity, &mut last_parent)), expected);
    };
    verify(&app, [true, false, true, false, false, false, false, true]);
    app.world.entity_mut(root).insert(SceneActive(false));
    verify(&app, [false; 8]);
}
