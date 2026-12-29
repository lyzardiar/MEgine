use super::{commit, editable, model, sample, time};
use crate::{gizmo_drag::{gizmo_scale_at, scene_ray}, state::{ActiveModal, EditorState, FocusPanel, FocusedInput, OpenMenu}};
use me_app::App;
use me_base::{Mat4, Quat, Vec2, Vec3};
use me_ecs::{Entity, WorldTransform};
use me_render::{ColliderOutline3D, ColliderOutlineShape3D, SkinnedMesh3D, ray_plane_intersect};
use me_scene::{SerializedRig3D, preview_rig_3d};
use me_ui::{UiRect, UiTree};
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

fn active(state: &EditorState, app: &App, entity: Entity) -> bool {
    !state.scene_is_2d && state.show_gizmos && !state.rect_tool && state.selected == Some(entity)
        && state.open_menu == OpenMenu::None && state.active_modal == ActiveModal::None && !state.tools.frame_dbg.frozen(0)
        && editable(state, app, entity) && state.scene_pickable(entity) && EditorState::is_entity_active(app, entity)
        && app.world.get::<SkinnedMesh3D>(entity).is_some_and(|skin| skin.enabled)
}

fn segment(lines: &mut Vec<ColliderOutline3D>, from: Vec3, to: Vec3, color: [f32; 4]) {
    if from.is_finite() && to.is_finite() {
        lines.push(ColliderOutline3D { shape: ColliderOutlineShape3D::Segment { to, color }, center: from, rotation: Quat::IDENTITY, sensor: false, selected: true });
    }
}

pub(crate) fn outlines(app: &App, state: &EditorState) -> Vec<ColliderOutline3D> {
    let Some(entity) = state.selected.filter(|&e| active(state, app, e)) else { return Vec::new(); };
    let Some(authored) = app.world.get::<SerializedRig3D>(entity) else { return Vec::new(); };
    let config = state.rig_3d.drag.as_ref().and_then(|drag| drag.config_if_current(state, app, entity)).unwrap_or(authored);
    let Some(ik) = config.two_bone_ik.as_ref().filter(|ik| ik.enabled) else { return Vec::new(); };
    let Some(preview) = sample(state, app, entity) else { return Vec::new(); };
    let Some((chain, model)) = preview.chain_points.zip(model(app, entity, config, &preview)) else { return Vec::new(); };
    let [root, mid, tip] = chain.map(|point| model.transform_point3(point));
    let mut lines = Vec::new();
    let chain_color = [0.34, 0.89, 0.54, 1.0];
    segment(&mut lines, root, mid, chain_color);
    segment(&mut lines, mid, tip, chain_color);
    let (_, rotation) = state.scene_camera_pose();
    for (handle, local) in Handle::points(ik.target, ik.pole) {
        let point = model.transform_point3(local);
        let color = handle.color();
        let size = gizmo_scale_at(state, point) * 0.08;
        let (x, y) = (rotation * Vec3::X * size, rotation * Vec3::Y * size);
        match handle {
            Handle::Target => {
                segment(&mut lines, tip, point, color);
                segment(&mut lines, point - x, point + x, color);
                segment(&mut lines, point - y, point + y, color);
            }
            Handle::Pole => {
                segment(&mut lines, mid, point, color);
                for (a, b) in [(x, y), (y, -x), (-x, -y), (-y, x)] { segment(&mut lines, point + a, point + b, color); }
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
    let preview = preview_rig_3d(&app.world, owner, before, time(state, owner)).ok()?;
    preview.chain_points?;
    let matrix = model(app, owner, before, &preview)?;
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
