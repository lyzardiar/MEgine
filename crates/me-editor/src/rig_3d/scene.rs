use super::{commit, editable, model, sample_config};
use crate::{gizmo_drag::{gizmo_scale_at, scene_ray}, state::{ActiveModal, EditorState, FocusPanel, FocusedInput, OpenMenu}};
use me_anim::{FootGroundingHits3D, Skeleton};
use me_app::App;
use me_base::{Mat4, Quat, Vec2, Vec3};
use me_ecs::{Entity, WorldTransform};
use me_render::{ColliderOutline3D, ColliderOutlineShape3D, SkinnedMesh3D, ray_plane_intersect};
use me_scene::{RigConstraint3D, RigJointRef3D, SerializedRig3D};
use me_ui::{UiRect, UiTree};
use std::collections::HashMap;
use winit::event::{ElementState, MouseButton};

#[derive(Clone, Copy)]
enum Handle { Target, Pole }

impl Handle {
    fn points(target: [f32; 3], pole: [f32; 3]) -> [(Self, Vec3); 2] {
        [(Self::Target, Vec3::from_array(target)), (Self::Pole, Vec3::from_array(pole))]
    }

    fn color(self) -> [f32; 4] {
        match self { Self::Target => [0.22, 0.74, 0.97, 1.0], Self::Pole => [0.96, 0.65, 0.14, 1.0] }
    }
}

pub(super) struct Drag {
    owner: Entity,
    before: SerializedRig3D,
    draft: SerializedRig3D,
    viewport: UiRect,
    world: Mat4,
    inverse: Mat4,
    plane: Vec3,
    normal: Vec3,
    start: Vec3,
    camera: (Vec3, Quat),
    handle: Handle,
    local: Vec3,
}

impl Drag {
    pub(super) fn config_if_current(&self, state: &EditorState, app: &App, entity: Entity) -> Option<&SerializedRig3D> {
        (self.owner == entity && active(state, app, entity) && state.scene_camera_pose() == self.camera
            && app.world.get::<WorldTransform>(entity).is_some_and(|world| world.to_mat4() == self.world)
            && app.world.get::<SerializedRig3D>(entity) == Some(&self.before)).then_some(&self.draft)
    }

    fn viewport_matches(&self, tree: &UiTree) -> bool {
        crate::workspace::find_rect(tree, "scene_view") == Some(self.viewport)
    }

    fn update(&mut self, now: Vec3) {
        let local = self.local + self.inverse.transform_vector3(now - self.start);
        if let Some(ik) = self.draft.two_bone_ik.as_mut() && local.is_finite() {
            match self.handle { Handle::Target => ik.target = local.to_array(), Handle::Pole => ik.pole = local.to_array() }
        }
    }
}

fn visible(state: &EditorState, app: &App, entity: Entity) -> bool {
    !state.scene_is_2d && state.show_gizmos && !state.rect_tool && state.selected == Some(entity)
        && state.open_menu == OpenMenu::None && state.active_modal == ActiveModal::None && !state.tools.frame_dbg.frozen(0)
        && state.inspected_entities() == [entity] && state.scene_pickable(entity) && EditorState::is_entity_active(app, entity)
        && app.world.get::<SkinnedMesh3D>(entity).is_some_and(|skin| skin.enabled)
}

fn active(state: &EditorState, app: &App, entity: Entity) -> bool {
    visible(state, app, entity) && editable(state, app, entity)
}

fn segment(lines: &mut Vec<ColliderOutline3D>, from: Vec3, to: Vec3, color: [f32; 4]) {
    if from.is_finite() && to.is_finite() {
        lines.push(ColliderOutline3D { shape: ColliderOutlineShape3D::Segment { to, color }, center: from, rotation: Quat::IDENTITY, sensor: false, selected: true });
    }
}

fn joint_index_map(skeleton: &Skeleton) -> HashMap<Vec<String>, Option<usize>> {
    let mut paths: Vec<Option<Vec<String>>> = Vec::with_capacity(skeleton.joints.len());
    let mut map: HashMap<Vec<String>, Option<usize>> = HashMap::new();
    for (index, joint) in skeleton.joints.iter().enumerate() {
        let path = match joint.parent {
            None => Some(vec![joint.name.clone()]),
            Some(parent) => paths.get(parent).and_then(Option::as_ref).map(|parent| {
                let mut next = parent.clone();
                next.push(joint.name.clone());
                next
            }),
        };
        if let Some(path) = &path {
            map.entry(path.clone()).and_modify(|v| *v = None).or_insert(Some(index));
        }
        paths.push(path);
    }
    map
}

fn joint_model_point(
    map: &HashMap<Vec<String>, Option<usize>>,
    model_space: &[Mat4],
    reference: &RigJointRef3D,
) -> Option<Vec3> {
    let index = (*map.get(&reference.path)?)?;
    model_space.get(index).map(|mat| mat.transform_point3(Vec3::ZERO))
}

fn cross_marker(lines: &mut Vec<ColliderOutline3D>, state: &EditorState, point: Vec3, rotation: Quat, scale: f32, color: [f32; 4]) {
    let size = gizmo_scale_at(state, point) * scale;
    let (x, y) = (rotation * Vec3::X * size, rotation * Vec3::Y * size);
    segment(lines, point - x, point + x, color);
    segment(lines, point - y, point + y, color);
}

fn diamond_marker(lines: &mut Vec<ColliderOutline3D>, state: &EditorState, point: Vec3, rotation: Quat, scale: f32, color: [f32; 4]) {
    let size = gizmo_scale_at(state, point) * scale;
    let (x, y) = (rotation * Vec3::X * size, rotation * Vec3::Y * size);
    for (a, b) in [(x, y), (y, -x), (-x, -y), (-y, x)] { segment(lines, point + a, point + b, color); }
}

fn draw_two_bone_ik(
    lines: &mut Vec<ColliderOutline3D>,
    state: &EditorState,
    model: Mat4,
    rotation: Quat,
    chain: [Vec3; 3],
    target: [f32; 3],
    pole: [f32; 3],
) {
    let [root, mid, tip] = chain.map(|point| model.transform_point3(point));
    let chain_color = [0.34, 0.89, 0.54, 1.0];
    segment(lines, root, mid, chain_color);
    segment(lines, mid, tip, chain_color);
    for (handle, local) in Handle::points(target, pole) {
        let point = model.transform_point3(local);
        let color = handle.color();
        match handle {
            Handle::Target => {
                segment(lines, tip, point, color);
                cross_marker(lines, state, point, rotation, 0.08, color);
            }
            Handle::Pole => {
                segment(lines, mid, point, color);
                diamond_marker(lines, state, point, rotation, 0.08, color);
            }
        }
    }
}

fn constraint_is_enabled(constraint: &RigConstraint3D) -> bool {
    match constraint {
        RigConstraint3D::TwoBoneIk(c) => c.enabled,
        RigConstraint3D::Aim(c) => c.enabled,
        RigConstraint3D::Parent(c) => c.enabled,
        RigConstraint3D::Rotation(c) => c.enabled,
        RigConstraint3D::Position(c) => c.enabled,
    }
}

pub(crate) fn outlines(app: &App, state: &EditorState) -> Vec<ColliderOutline3D> {
    let Some(entity) = state.selected.filter(|&e| visible(state, app, e)) else { return Vec::new(); };
    let Some(authored) = app.world.get::<SerializedRig3D>(entity) else { return Vec::new(); };
    let config = state.rig_3d.drag.as_ref().and_then(|drag| drag.config_if_current(state, app, entity)).unwrap_or(authored);
    let has_legacy = config.two_bone_ik.as_ref().is_some_and(|ik| ik.enabled);
    let has_constraints = config.constraints.iter().any(constraint_is_enabled);
    let has_foot_ik = config.foot_ik.as_ref().is_some_and(|f| f.enabled && !f.feet.is_empty());
    if !has_legacy && !has_constraints && !has_foot_ik { return Vec::new(); }
    let preview_opt = if state.is_playing || state.is_paused {
        None
    } else {
        let Ok(preview) = sample_config(state, app, entity, config) else { return Vec::new(); };
        Some(preview)
    };
    let (model, ms, legacy_chain) = if let Some(preview) = preview_opt.as_ref() {
        let Some(m) = model(app, entity, preview) else { return Vec::new(); };
        (m, preview.matrices.model_space.as_slice(), preview.chain_points)
    } else {
        let Some(wt) = app.world.get::<WorldTransform>(entity) else { return Vec::new(); };
        let Some(skin) = app.world.get::<me_anim::SkinMatrices>(entity) else { return Vec::new(); };
        (wt.to_mat4(), skin.model_space.as_slice(), None)
    };
    let (_, rotation) = state.scene_camera_pose();
    let mut lines = Vec::new();

    if let (Some(ik), Some(chain)) = (config.two_bone_ik.as_ref().filter(|ik| ik.enabled), legacy_chain) {
        draw_two_bone_ik(&mut lines, state, model, rotation, chain, ik.target, ik.pole);
    }

    let joint_map = (has_constraints || has_foot_ik)
        .then(|| app.world.get::<Skeleton>(entity).map(joint_index_map))
        .flatten();
    if let Some(map) = joint_map.as_ref() {
        for constraint in config.constraints.iter().filter(|c| constraint_is_enabled(c)) {
            match constraint {
                RigConstraint3D::TwoBoneIk(ik) => {
                    if let (Some(r), Some(m), Some(t)) = (
                        joint_model_point(map, ms, &ik.root),
                        joint_model_point(map, ms, &ik.mid),
                        joint_model_point(map, ms, &ik.tip),
                    ) {
                        draw_two_bone_ik(&mut lines, state, model, rotation, [r, m, t], ik.target, ik.pole);
                    }
                }
                RigConstraint3D::Aim(aim) => {
                    if let Some(joint_m) = joint_model_point(map, ms, &aim.joint) {
                        let joint_w = model.transform_point3(joint_m);
                        let target_w = model.transform_point3(Vec3::from_array(aim.target));
                        let color = [0.95, 0.36, 0.78, 1.0];
                        segment(&mut lines, joint_w, target_w, color);
                        cross_marker(&mut lines, state, target_w, rotation, 0.07, color);
                    }
                }
                RigConstraint3D::Parent(p) => {
                    if let (Some(j), Some(s)) = (joint_model_point(map, ms, &p.joint), joint_model_point(map, ms, &p.source_joint)) {
                        let (jw, sw) = (model.transform_point3(j), model.transform_point3(s));
                        let color = [0.68, 0.50, 0.98, 1.0];
                        segment(&mut lines, sw, jw, color);
                        diamond_marker(&mut lines, state, jw, rotation, 0.05, color);
                    }
                }
                RigConstraint3D::Rotation(r) => {
                    if let (Some(j), Some(s)) = (joint_model_point(map, ms, &r.joint), joint_model_point(map, ms, &r.source_joint)) {
                        let (jw, sw) = (model.transform_point3(j), model.transform_point3(s));
                        let color = [0.38, 0.65, 0.98, 1.0];
                        segment(&mut lines, sw, jw, color);
                        diamond_marker(&mut lines, state, jw, rotation, 0.045, color);
                    }
                }
                RigConstraint3D::Position(p) => {
                    if let (Some(j), Some(s)) = (joint_model_point(map, ms, &p.joint), joint_model_point(map, ms, &p.source_joint)) {
                        let (jw, sw) = (model.transform_point3(j), model.transform_point3(s));
                        let color = [0.22, 0.88, 0.76, 1.0];
                        segment(&mut lines, sw, jw, color);
                        cross_marker(&mut lines, state, jw, rotation, 0.045, color);
                    }
                }
            }
        }
        if let Some(foot_ik) = config.foot_ik.as_ref().filter(|f| f.enabled) {
            let hits = app.world.get::<FootGroundingHits3D>(entity);
            for (i, foot) in foot_ik.feet.iter().enumerate() {
                if let (Some(h), Some(k), Some(a)) = (
                    joint_model_point(map, ms, &foot.hip),
                    joint_model_point(map, ms, &foot.knee),
                    joint_model_point(map, ms, &foot.ankle),
                ) {
                    let leg_color = [0.40, 0.86, 0.56, 1.0];
                    segment(&mut lines, model.transform_point3(h), model.transform_point3(k), leg_color);
                    segment(&mut lines, model.transform_point3(k), model.transform_point3(a), leg_color);
                }
                if let Some(ankle_m) = joint_model_point(map, ms, &foot.ankle) {
                    let hit = hits.and_then(|h| h.hits.get(i)).filter(|h| h.grounded);
                    let ankle_w = model.transform_point3(ankle_m);
                    let origin_w = ankle_w + Vec3::Y * foot_ik.ray_origin_offset_y;
                    let end_w = origin_w - Vec3::Y * foot_ik.ray_distance;
                    let ray_color = if hit.is_some() { [0.25, 0.95, 0.45, 1.0] } else { [0.96, 0.65, 0.14, 1.0] };
                    segment(&mut lines, origin_w, end_w, ray_color);
                    if let Some(hit) = hit {
                        let hit_w = model.transform_point3(hit.point_model);
                        let normal_w = model.transform_vector3(hit.normal_model).normalize_or_zero();
                        let size = gizmo_scale_at(state, hit_w) * 0.09;
                        diamond_marker(&mut lines, state, hit_w, rotation, 0.07, ray_color);
                        if normal_w.length_squared() > 0.0 {
                            segment(&mut lines, hit_w, hit_w + normal_w * size * 1.5, [0.45, 1.0, 0.65, 1.0]);
                        }
                    }
                }
            }
        }
    }
    lines
}

pub(super) fn screen(state: &EditorState, viewport: UiRect, point: Vec3) -> Option<Vec2> {
    let camera = state.build_scene_camera((viewport.width / viewport.height.max(1.0)).max(0.25));
    let clip = camera.proj * camera.view * point.extend(1.0);
    if !clip.is_finite() || clip.w <= 0.0 { return None; }
    let ndc = clip.truncate() / clip.w;
    if ndc.x.abs() > 1.0 || ndc.y.abs() > 1.0 || !(0.0..=1.0).contains(&ndc.z) { return None; }
    Some(Vec2::new(viewport.x + (ndc.x + 1.0) * viewport.width * 0.5, viewport.y + (1.0 - ndc.y) * viewport.height * 0.5))
}

pub(crate) fn pointer(state: &mut EditorState, app: &mut App, tree: &UiTree, cursor: [f32; 2], button: MouseButton, input: ElementState, allowed: bool) -> bool {
    if state.rig_3d.drag.is_some() {
        if button == MouseButton::Right && input.is_pressed() { cancel_drag(state); }
        if button == MouseButton::Left && !input.is_pressed() {
            motion(state, app, Some(tree), cursor);
            if let Some(drag) = state.rig_3d.drag.take() { commit(state, app, drag.owner, drag.draft, "Move 3D IK Handle"); }
        }
        return true;
    }
    if button != MouseButton::Left || !input.is_pressed() { return false; }
    let hit = crate::controls_ctx::hover_name(tree, cursor[0], cursor[1]);
    if super::inspector::picker_row(&hit) {
        if state.open_menu == OpenMenu::CanvasPicker {
            super::command(&hit, state, app);
            if hit.starts_with("Rig3dPage_") { state.menu_navigation.reset(); }
        }
        return true;
    }
    if !allowed || state.focused_input != FocusedInput::None || hit != "scene_view" { return false; }
    let Some(drag) = begin(state, app, tree, cursor) else { return false; };
    state.focus_panel = FocusPanel::Scene;
    state.rig_3d.drag = Some(drag);
    true
}

fn begin(state: &EditorState, app: &App, tree: &UiTree, cursor: [f32; 2]) -> Option<Drag> {
    let owner = state.selected.filter(|&entity| active(state, app, entity))?;
    let viewport = crate::workspace::find_rect(tree, "scene_view")?;
    let before = app.world.get::<SerializedRig3D>(owner)?;
    let ik = before.two_bone_ik.as_ref().filter(|ik| ik.enabled)?;
    let preview = sample_config(state, app, owner, before).ok()?;
    preview.chain_points?;
    let matrix = model(app, owner, &preview)?;
    if matrix.determinant() == 0.0 { return None; }
    let inverse = matrix.inverse();
    if !inverse.is_finite() { return None; }
    let (handle, local, plane, _) = Handle::points(ik.target, ik.pole).into_iter().filter_map(|(handle, local)| {
        let point = matrix.transform_point3(local);
        let distance = screen(state, viewport, point)?.distance_squared(Vec2::from_array(cursor));
        (distance <= 100.0).then_some((handle, local, point, distance))
    }).min_by(|a, b| a.3.total_cmp(&b.3))?;
    let camera = state.scene_camera_pose();
    let normal = camera.1 * Vec3::NEG_Z;
    let start = ray_plane_intersect(scene_ray(state, cursor, viewport), plane, normal)?;
    let world = app.world.get::<WorldTransform>(owner)?.to_mat4();
    Some(Drag { owner, before: before.clone(), draft: before.clone(), viewport, world, inverse, plane, normal, start, camera, handle, local })
}

pub(crate) fn motion(state: &mut EditorState, app: &App, tree: Option<&UiTree>, cursor: [f32; 2]) -> bool {
    let Some(mut drag) = state.rig_3d.drag.take() else { return false; };
    if tree.is_some_and(|tree| drag.viewport_matches(tree)) && drag.config_if_current(state, app, drag.owner).is_some() {
        if let Some(now) = ray_plane_intersect(scene_ray(state, cursor, drag.viewport), drag.plane, drag.normal) { drag.update(now); }
        state.rig_3d.drag = Some(drag);
    }
    true
}

pub(crate) fn refresh(state: &mut EditorState, app: &App, tree: &UiTree) {
    if state.rig_3d.drag.as_ref().is_some_and(|drag| !drag.viewport_matches(tree) || drag.config_if_current(state, app, drag.owner).is_none()) { cancel_drag(state); }
}

pub(crate) fn cancel_drag(state: &mut EditorState) -> bool { state.rig_3d.drag.take().is_some() }
