use super::*;
use crate::controls::EditorInputController;
use me_anim::ik2d::{Plane2D, wrap_180};
use me_base::{Mat4, Quat};
use me_ecs::{LocalTransform, ParentEntity};
use me_render::sprite_ik::{IkEffector2D, SpriteIk2D, TwoBoneIkChain2D};
use me_scene::{SceneName, SceneOp, TransactionBatch};
use std::collections::HashSet;
use winit::{event::{ElementState, MouseButton}, keyboard::ModifiersState};

const RADIUS: f32 = 22.0;
const HIT_RADIUS: f32 = 27.0;
const GRIP_HALF: f32 = 6.0;

pub(super) struct Handle {
    pub target: Entity,
    matrix: Mat4,
    center_heading: Vec2,
    key: String,
    chains: Vec<(Entity, u32)>,
    dim: bool,
    ring: bool,
    color: [f32; 4],
}

pub(super) fn handles(hosts: &[pose::Host<'_>]) -> Vec<Handle> {
    let mut targets = HashSet::new();
    let mut keys = HashSet::new();
    let mut handles: Vec<Handle> = Vec::new();
    for host in hosts {
        for chain in &host.chains {
            let Some((target, matrix)) = chain.target else { continue };
            let ring = chain.authored.constrain_effector_rotation && matches!(chain.authored.effector, IkEffector2D::Joint { .. });
            let chain_key = (host.entity, chain.authored.id);
            if !targets.insert(target) {
                if let Some(handle) = handles.iter_mut().find(|handle| handle.target == target) {
                    handle.ring |= ring;
                    handle.dim &= host.chains.len() > 2;
                    handle.chains.push(chain_key);
                }
                continue;
            }
            let mut key = chain.authored.id.to_string();
            if !keys.insert(chain.authored.id) { key = format!("{key}_{}", host.entity.to_bits()); }
            let heading = Plane2D::from(matrix).x;
            handles.push(Handle { target, matrix, center_heading: Vec2::new(heading.x, -heading.y).normalize_or(Vec2::X),
                key, chains: vec![chain_key], dim: host.chains.len() > 2, ring, color: Reading::of(chain).color() });
        }
    }
    handles
}

impl Handle {
    fn name(&self, rotate: bool) -> String { format!("{}{}", if rotate { ROTATE } else { TARGET }, self.key) }

    pub(super) fn prominent(&self, state: &EditorState) -> bool {
        state.ik2d_drag.as_ref().is_some_and(|drag| drag.target == self.target)
            || state.ik2d_hover.as_deref().is_some_and(|name| name == self.name(false) || name == self.name(true))
    }

    pub(super) fn draw(&self, draw: &mut Draw<'_>, state: &EditorState, app: &App, project: impl Fn(Vec3) -> Vec2) {
        let center = project(self.matrix.w_axis.truncate());
        let heading = self.center_heading;
        let grip = center + heading * RADIUS;
        let active = state.ik2d_drag.as_ref().filter(|drag| drag.target == self.target);
        let prominent = self.prominent(state);
        let expanded = state.ik2d_expanded_chain.is_some_and(|chain| self.chains.contains(&chain));
        draw.alpha = if self.dim && !prominent && !expanded { 0.18 } else { 1.0 };
        if self.ring && !state.is_playing {
            let rotate = self.name(true);
            let ring = draw.rect(&rotate, center, HIT_RADIUS * 2.0, [0.0; 4], [0.0; 4], false);
            let ring_center = Vec2::splat(HIT_RADIUS);
            let mut ring_draw = draw.child(ring, HIT_RADIUS * 2.0);
            ring_draw.arc(32, [0.0, std::f32::consts::TAU], |a| ring_center + offset(a, RADIUS), if prominent { WHITE } else { self.color }, 1.2, false);
            ring_draw.line(ring_center + heading * 9.0, ring_center + grip - center, pk::AXIS_X, 1.5, false);
            ring_draw.rect(&format!("{rotate}::grip"), ring_center + grip - center, 12.0, faded(pk::AXIS_X, 0.25), pk::AXIS_X, false);
            if let Some(drag) = active.filter(|drag| drag.rotate) {
                if drag.snapping {
                    for i in 0..24 {
                        let a = i as f32 * std::f32::consts::TAU / 24.0;
                        draw.line(center + offset(a, 23.0), center + offset(a, 27.0), WHITE, 1.0, false);
                    }
                }
                let degrees = (-heading.y).atan2(heading.x).to_degrees();
                draw.badge(center + Vec2::new(29.0, -21.0), &format!("Target θ: {degrees:.1}° · Tip +X"), WHITE);
            }
        }
        let name = self.name(false);
        let target = draw.rect(&name, center, 14.0, [0.0; 4], [0.0; 4], !state.is_playing);
        let mut target_draw = draw.child(target, 14.0);
        let aim = Vec2::splat(7.0);
        target_draw.rect(&format!("{name}::frame"), aim, 10.0, [0.0; 4], if prominent { WHITE } else { self.color }, false);
        for axis in [Vec2::X, Vec2::Y] { target_draw.line(aim - axis * 7.0, aim + axis * 7.0, self.color, 1.5, false); }
        target_draw.rect(&format!("{name}::core"), aim, 3.0, self.color, [0.0; 4], false);
        if let Some(horizontal) = active.and_then(|drag| drag.axis) {
            let axis = if horizontal { Vec2::X } else { Vec2::Y };
            let length = draw.viewport.width + draw.viewport.height;
            draw.line(center - axis * length, center + axis * length, if horizontal { pk::AXIS_X } else { pk::AXIS_Y }, 1.0, false);
        }
        if prominent && active.is_none() {
            let label = app.world.get::<SceneName>(self.target).map_or("Target", |label| label.0.as_str());
            let cid = self.key.split('_').next().unwrap_or(&self.key);
            draw.badge(center + Vec2::new(15.0, -18.0), &format!("⌖ {label} (#{cid})"), WHITE);
        }
    }
}

/// Use the actual overlay nodes and their unclipped logical pixel positions. Only
/// a Scene hit can reach P2. Popup and toolbar ownership is resolved first.
fn hit(tree: &UiTree, point: Vec2) -> Option<(String, UiRect)> {
    let mut node = tree.hit_test(point.x, point.y)?;
    let viewport = loop {
        let item = tree.get(node)?;
        if item.style.popup || matches!(item.name.as_str(), "SceneToolsOverlay" | "SceneViewOverlay" | "SceneToolRail" | "SceneTileAnimOverlay") { return None; }
        if matches!(item.kind, WidgetKind::ViewportSlot { view_id: 0, .. }) { break item }
        node = item.parent?;
    };
    let rect = viewport.computed_rect;
    if !rect.contains(point.x, point.y) { return None; }
    let local = point - Vec2::new(rect.x, rect.y);
    let nodes = || viewport.children.iter().rev().filter_map(|&child| tree.get(child));
    for item in nodes().filter(|item| item.name.starts_with(TARGET) && is_handle(&item.name)) {
        let start = Vec2::from_array(item.style.absolute_pos?);
        if (local - start - Vec2::splat(7.0)).abs().max_element() <= 7.0 { return Some((item.name.clone(), rect)); }
    }
    for item in nodes().filter(|item| item.name.starts_with(ROTATE) && is_handle(&item.name)) {
        let start = Vec2::from_array(item.style.absolute_pos?);
        let center = start + Vec2::splat(HIT_RADIUS);
        let radius = (local - center).length();
        let grip_name = format!("{}::grip", item.name);
        let grip = item.children.iter().filter_map(|&id| tree.get(id)).find(|item| item.name == grip_name).and_then(|item| item.style.absolute_pos)
            .is_some_and(|p| (local - start - Vec2::from_array(p) - Vec2::splat(GRIP_HALF)).abs().max_element() <= GRIP_HALF);
        if (17.0..=HIT_RADIUS).contains(&radius) || grip {
            return Some((item.name.clone(), rect));
        }
    }
    None
}

pub(crate) struct IkSceneDragSession {
    target: Entity,
    before: LocalTransform,
    draft: LocalTransform,
    selection: Option<Entity>,
    sources: Vec<(Entity, TwoBoneIkChain2D)>,
    preview: Option<crate::timeline_2d_actions::PreviewSession2D>,
    parent: Option<(Entity, Option<Mat4>)>,
    rotate: bool,
    start: Vec2,
    center: Vec2,
    start_world: Vec3,
    start_heading: f32,
    parent_inverse: Mat4,
    parent_plane: Plane2D,
    pixel_scale: f32,
    axis: Option<bool>,
    snapping: bool,
}

fn parent_transform(app: &App, target: Entity) -> Option<(Entity, Option<Mat4>)> {
    let parent = app.world.get::<ParentEntity>(target)?.0;
    Some((parent, crate::lighting_2d_actions::transform(&app.world, parent)))
}

impl IkSceneDragSession {
    fn valid(&self, state: &EditorState, app: &App) -> bool {
        enabled(state) && state.selected == self.selection && state.anim2d.preview == self.preview
            && app.world.get::<LocalTransform>(self.target) == Some(&self.draft) && parent_transform(app, self.target) == self.parent
            && self.sources.iter().all(|(host, source)| {
                crate::inspector_ik2d::target_lock(state, app, *host, self.target, !self.rotate).is_none()
                    && source.target.resolve_target(&app.world) == Some(self.target)
                    && app.world.get::<SpriteIk2D>(*host).is_some_and(|ik| ik.enabled && ik.solvers.contains(source))
            })
    }

    fn begin(app: &App, state: &EditorState, handle: &Handle, viewport: UiRect, point: Vec2, rotate: bool) -> Option<Self> {
        let target = handle.target;
        let before = *app.world.get::<LocalTransform>(target)?;
        let preview = crate::timeline_2d_actions::pose(state, app);
        let parent = match app.world.get::<ParentEntity>(target) {
            Some(parent) => pose::model(app, state, preview.as_ref(), parent.0)?,
            None => Mat4::IDENTITY,
        };
        let parent_inverse = parent.inverse();
        if !parent_inverse.is_finite() { return None; }
        let parent_plane = Plane2D::from(parent);
        if rotate { parent_plane.inverse_vector(Vec2::X)?; }
        let start_world = handle.matrix.w_axis.truncate();
        let center = crate::scene_skin2d_overlay::project(state, [viewport.width, viewport.height], start_world) + Vec2::new(viewport.x, viewport.y);
        let start_heading = (-handle.center_heading.y).atan2(handle.center_heading.x).to_degrees();
        let pixel_scale = crate::scene_skin2d_overlay::project_scale(state, viewport.height);
        if !pixel_scale.is_finite() || pixel_scale <= 0.0 || rotate && !handle.ring { return None; }
        let sources = handle.chains.iter().map(|&(host, cid)| {
            let chain = app.world.get::<SpriteIk2D>(host)?.solvers.iter().find(|chain| chain.id == cid && chain.enabled)?;
            Some((host, chain.clone()))
        }).collect::<Option<Vec<_>>>()?;
        let drag = Self { target, before, draft: before, rotate, start: point, center, start_world, selection: state.selected,
            sources, preview: state.anim2d.preview, parent: parent_transform(app, target),
            start_heading, parent_inverse, parent_plane, pixel_scale, axis: None, snapping: false };
        drag.valid(state, app).then_some(drag)
    }

    fn update(&mut self, app: &mut App, cursor: Vec2, modifiers: ModifiersState, snap: Option<f32>) {
        let delta = cursor - self.start;
        let shift = modifiers.shift_key();
        let mut draft = self.before;
        if self.rotate {
            let angle = |point: Vec2| { let p = point - self.center; (-p.y).atan2(p.x).to_degrees() };
            self.snapping = shift || modifiers.control_key();
            if (cursor - self.center).length_squared() >= 1.0 && delta != Vec2::ZERO {
                let raw = wrap_180(angle(cursor) - angle(self.start));
                let delta = if self.snapping { (raw / 15.0).round() * 15.0 } else { raw };
                let direction = |degrees: f32| offset(degrees.to_radians(), 1.0);
                if delta != 0.0 && let Some(a) = self.parent_plane.inverse_vector(direction(self.start_heading))
                    && let Some(b) = self.parent_plane.inverse_vector(direction(self.start_heading + delta)) {
                    let local = a.perp_dot(b).atan2(a.dot(b));
                    draft.rotation = (Quat::from_rotation_z(local) * self.before.rotation_quat()).normalize().to_array();
                }
            }
        } else {
            if !shift { self.axis = None; }
            else if self.axis.is_none() && delta.length() > 3.0 { self.axis = Some(delta.x.abs() >= delta.y.abs()); }
            if delta != Vec2::ZERO && (!shift || self.axis.is_some()) {
                let mut world = self.start_world + Vec3::new(delta.x, -delta.y, 0.0) / self.pixel_scale;
                if let Some(increment) = snap.filter(|i| i.is_finite() && *i > 0.0) {
                    world.x = (world.x / increment).round() * increment;
                    world.y = (world.y / increment).round() * increment;
                }
                match self.axis {
                    Some(true) => world.y = self.start_world.y,
                    Some(false) => world.x = self.start_world.x,
                    None => {}
                }
                draft.translation = self.parent_inverse.transform_point3(world).to_array();
            }
        }
        if self.draft != draft && draft.to_affine().is_finite() && let Some(mut transform) = app.world.get_mut::<LocalTransform>(self.target) {
            *transform = draft;
            self.draft = draft;
            app.tick_edit_only();
        }
    }
}

pub(crate) fn finish(state: &mut EditorState, app: &mut App, commit: bool) -> bool {
    let Some(drag) = state.ik2d_drag.take() else { return false };
    let commit = commit && drag.valid(state, app);
    if !commit || drag.before != drag.draft { state.last_click = None; }
    if drag.before == drag.draft { return true; }
    // A separate edit may already own another channel or the whole transform.
    if let Some(mut local) = app.world.get_mut::<LocalTransform>(drag.target) {
        if drag.rotate && local.rotation == drag.draft.rotation { local.rotation = drag.before.rotation; }
        if !drag.rotate && local.translation == drag.draft.translation { local.translation = drag.before.translation; }
    }
    if commit {
        let label = if drag.rotate { "Rotate IK Target 2D" } else { "Move IK Target 2D" };
        let LocalTransform { translation, rotation, scale, .. } = drag.draft;
        state.commit_tx(app, TransactionBatch { label: label.into(), ops: vec![SceneOp::SetTransform { entity_bits: drag.target.to_bits(),
            translation, rotation, scale }] });
    }
    app.tick_edit_only();
    true
}

pub(crate) fn cancel_if_hidden(state: &mut EditorState, app: &mut App, tree: &UiTree) -> bool {
    if state.ik2d_drag.as_ref().is_some_and(|drag| !drag.valid(state, app)
        || !tree.iter().any(|(_, node)| matches!(node.kind, WidgetKind::ViewportSlot { view_id: 0, .. }))) {
        return finish(state, app, false);
    }
    false
}

pub(crate) fn preview_translation(state: &EditorState) -> Option<(Entity, [f32; 3])> {
    let drag = state.ik2d_drag.as_ref()?;
    (!drag.rotate && drag.before.translation != drag.draft.translation).then_some((drag.target, drag.draft.translation))
}

impl EditorInputController {
    pub(crate) fn ik2d_pointer(&mut self, button: MouseButton, event: ElementState, tree: &UiTree, state: &mut EditorState, app: &mut App) -> bool {
        if state.ik2d_drag.is_some() {
            if button == MouseButton::Left && !event.is_pressed() {
                cancel_if_hidden(state, app, tree);
                finish(state, app, true);
            }
            return true;
        }
        if button != MouseButton::Left || !event.is_pressed() || self.active_drag.is_some() || self.space_held || !enabled(state)
            || state.is_playing || state.open_menu != crate::state::OpenMenu::None || state.active_modal != crate::state::ActiveModal::None
            || state.code.debugger.paused.is_some() || state.skin2d.brush.active() || state.tile_brush.mode().is_some() { return false; }
        let point = Vec2::from_array(self.cursor_px);
        let Some((name, viewport)) = hit(tree, point) else { return false };
        let rotate = name.starts_with(ROTATE);
        let preview = crate::timeline_2d_actions::pose(state, app);
        let Some(handle) = handles(&pose::collect(app, state, preview.as_ref())).into_iter().find(|handle| handle.name(rotate) == name) else { return true };
        if state.game_input.captured {
            state.release_game_input();
            state.flush_game_pointer(app);
        }
        crate::keyboard::finish_text_focus(state, app);
        state.focus_panel = FocusPanel::Scene;
        let select = !rotate && (self.modifiers.alt_key() || state.register_click(&name));
        if rotate || select { state.last_click = None; }
        if select { state.select_entity(Some(handle.target), app); }
        else { state.ik2d_drag = IkSceneDragSession::begin(app, state, &handle, viewport, point, rotate); }
        true
    }

    pub(crate) fn ik2d_motion(&mut self, tree: Option<&UiTree>, state: &mut EditorState, app: &mut App) -> bool {
        let point = Vec2::from_array(self.cursor_px);
        state.ik2d_hover = tree.filter(|_| state.selected.is_some() && enabled(state) && !state.is_playing).and_then(|tree| hit(tree, point)).map(|(name, _)| name);
        if let Some(tree) = tree {
            if cancel_if_hidden(state, app, tree) { return true; }
        } else if state.ik2d_drag.as_ref().is_some_and(|drag| !drag.valid(state, app)) { return finish(state, app, false); }
        let Some(drag) = &mut state.ik2d_drag else { return false };
        let snap = (state.snap_enabled || self.modifiers.control_key()).then_some(state.snap_increment);
        drag.update(app, point, self.modifiers, snap);
        true
    }
}
