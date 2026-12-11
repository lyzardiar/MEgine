//! Scene view 0 skeleton and mesh guides with stable joint picking.
use crate::{kit, state::{EditorState, FocusPanel}, theme_ext::{hex, pk}, timeline_2d_actions as tl, timeline_2d_bones as bones};
use me_anim::{TrackProperty2D, shortest_angle_delta_deg};
use me_app::App;
use me_asset::{JointPose2D, SpriteAssetIndex};
use me_base::{Mat4, Vec2, Vec3};
use me_ecs::{Entity, World};
use me_render::{ExtractedSprite, SpriteRenderer, SpriteTexture, sprite_assets::SpriteReference, sprite_skin::{ExtractedSpriteSkin2D, SpriteRigAssets2D, SpriteSkin2D, SpriteSkinEvaluation2D, SpriteSkinPose2D}};
use me_scene::animation_2d::{AnimationPlayer2D, AnimationPose2D, AnimationValue2D};
use me_ui::{FontKind, UiNodeId, UiRect, UiStyle, UiTree, WidgetKind};

const BONE: [f32; 4] = hex(0x38BDF8);
const SELECTED: [f32; 4] = hex(0xFF8E26);
const WIRE: [f32; 4] = [0.22, 0.74, 0.97, 0.45];
const JOINT: &str = "scene_view::bone_joint_";
const ROTATE: &str = "scene_view::bone_rotate_";

pub(crate) fn handle_id(name: &str) -> Option<(u32, bool)> {
    name.strip_prefix(JOINT).and_then(|id| id.parse().ok()).map(|id| (id, false))
        .or_else(|| name.strip_prefix(ROTATE).and_then(|id| id.parse().ok()).map(|id| (id, true)))
}

fn entity(state: &EditorState, world: &World) -> Option<Entity> {
    let selected = state.selected?;
    let active = |e| world.get::<SpriteSkin2D>(e).is_some_and(|s| s.enabled && s.shared_member.is_none());
    if let Some(p) = world.get::<AnimationPlayer2D>(selected) {
        if let Some((e, _)) = bones::selected(state, world).filter(|(e, _)| active(*e))
            && e_is_self_or_bound(world, p, selected, e) { return Some(e); }
        if !active(selected) {
            return p.bindings().iter().filter_map(|(slot, target)| target.target(world).filter(|&e| active(e)).map(|e| (*slot, e)))
                .min_by_key(|&(slot, _)| slot).map(|(_, e)| e);
        }
    }
    active(selected).then_some(selected)
}

fn e_is_self_or_bound(world: &World, player: &AnimationPlayer2D, owner: Entity, target: Entity) -> bool {
    owner == target || player.bindings().values().any(|binding| binding.target(world) == Some(target))
}

pub(crate) fn lookup_texture(state: &EditorState, reference: &SpriteReference) -> Option<SpriteTexture> {
    if reference.is_empty() { return None; }
    let revision = state.asset_index_revision;
    let mut cache = state.skin2d.textures.borrow_mut();
    if cache.0 != revision { *cache = (revision, Default::default()); }
    if let Some(texture) = cache.1.get(reference) { return *texture; }
    let resolve = || {
        let index = SpriteAssetIndex::scan(&state.project_root).ok()?;
        let source = index.resolve(reference.guid, &reference.path).ok()?;
        let size = source.dimensions().ok()?;
        let region = source.meta.sprite.region(size, reference.slice_id).ok()?;
        Some(SpriteTexture { texture_size: size, rect_px: region.rect_px, pivot: region.pivot,
            pixels_per_unit: region.pixels_per_unit, ..Default::default() })
    };
    let texture = resolve();
    if cache.1.len() >= 64 { cache.1.clear(); }
    cache.1.insert(reference.clone(), texture);
    texture
}

pub(crate) fn sprite_reference(pose: Option<&AnimationPose2D>, entity: Entity, sprite: &SpriteRenderer) -> SpriteReference {
    pose.and_then(|preview| preview.writes().iter().rev().find_map(|write| {
        if write.channel.target != entity || write.channel.property != TrackProperty2D::SpriteFrame { return None; }
        match &write.value { AnimationValue2D::Sprite(value) => Some(value.clone()), _ => None }
    })).unwrap_or_else(|| SpriteReference { guid: sprite.sprite_guid, path: sprite.sprite_path.clone(), slice_id: sprite.sprite_slice_id })
}

fn evaluate(state: &EditorState, app: &App, entity: Entity, wire: bool) -> Option<(SpriteSkinEvaluation2D, bool)> {
    let world = &app.world;
    if state.hidden_entities.contains(&entity.to_bits()) || !EditorState::is_entity_active(app, entity) { return None; }
    let sprite = world.get::<SpriteRenderer>(entity).filter(|s| s.enabled)?;
    let skin = world.get::<SpriteSkin2D>(entity).filter(|s| s.enabled && s.shared_member.is_none())?;
    let rig = world.get_resource::<SpriteRigAssets2D>()?.resolve(skin).ok()?.clone();
    let animated = world.get::<SpriteSkinPose2D>(entity);
    let preview = tl::pose(state, app);
    let final_pose = preview.is_none().then(|| world.get::<me_render::sprite_ik::SpriteIkReadout2D>(entity).and_then(|readout| readout.pose())).flatten();
    let mut pose = final_pose.or(animated).cloned().unwrap_or_default();
    let reference = sprite_reference(preview.as_ref(), entity, sprite);
    if let Some(preview) = preview {
        for write in preview.writes().iter().filter(|w| w.channel.target == entity) {
            match (&write.channel.property, &write.value) {
                (TrackProperty2D::BonePose2D(id), AnimationValue2D::BonePose2D(value)) => { pose.overrides.insert(*id, *value); }
                _ => {}
            }
        }
    }
    let model = crate::lighting_2d_actions::transform(world, entity)?;
    let texture = wire.then(|| lookup_texture(state, &reference)).flatten();
    let extracted = ExtractedSprite { entity, sort_key: Default::default(), sprite_guid: reference.guid, sprite_path: reference.path,
        sprite_slice_id: reference.slice_id, draw_mode: sprite.draw_mode, tile_mode: sprite.tile_mode, adaptive_threshold: sprite.adaptive_threshold, size: sprite.size, missing_texture: false, light_mode: sprite.light_mode, normal_scale: 0.0,
        model, color: sprite.color, flip_x: sprite.flip_x, flip_y: sprite.flip_y, skin: Some(ExtractedSpriteSkin2D { rig, pose, shared: None }) };
    Some((extracted.evaluate_skin(texture.unwrap_or_default())?, texture.is_some()))
}

pub(crate) fn project(state: &EditorState, [w, h]: [f32; 2], world: Vec3) -> Vec2 {
    let scale = project_scale(state, h);
    let point = world - state.cam_target;
    Vec2::new(w * 0.5 + point.x * scale, h * 0.5 - point.y * scale)
}

pub(crate) fn project_scale(state: &EditorState, height: f32) -> f32 {
    height / ((state.cam_distance * 0.45).max(0.5) * 2.0)
}

#[allow(unused_imports)] // Consumed by the weight brush acceptance replay.
pub(crate) use crate::inspector_skin2d::brush::weight_brush_probe;

pub(crate) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, size: [f32; 2]) {
    if state.skin2d.brush.active() {
        if matches!(tree.get(parent).map(|node| &node.kind), Some(WidgetKind::ViewportSlot { view_id: 0, .. })) {
            crate::inspector_skin2d::brush::draw(tree, parent, app, state, size);
        }
        return;
    }
    if !state.scene_is_2d || !state.show_gizmos || !(state.skin2d.show_bones || state.skin2d.show_wire) || state.tile_brush.mode().is_some() { return; }
    if !matches!(tree.get(parent).map(|node| &node.kind), Some(WidgetKind::ViewportSlot { view_id: 0, .. })) { return; }
    let Some(entity) = entity(state, &app.world) else { return };
    let Some((geometry, wire)) = evaluate(state, app, entity, state.skin2d.show_wire) else { return };
    let view = UiRect { x: 0.0, y: 0.0, width: size[0], height: size[1] };
    let screen = |p| project(state, size, p);
    if wire {
        let screen_vertices: Vec<_> = geometry.vertices.iter().map(|v| screen(v.world_position)).collect();
        let mut edges = std::collections::HashSet::new();
        for tri in geometry.indices().chunks_exact(3) {
            for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                if edges.insert((a.min(b), a.max(b))) {
                    stroke(tree, parent, view, [screen_vertices[a as usize], screen_vertices[b as usize]], WIRE, 1.0, false, "wire");
                }
            }
        }
    }
    if !state.skin2d.show_bones { return; }
    let selected = bones::selected(state, &app.world).and_then(|(e, id)| (e == entity).then_some(id));
    for joint in &geometry.joints {
        let origin = screen(joint.world_from_joint.transform_point3(Vec3::ZERO));
        let color = if selected == Some(joint.id) { SELECTED } else { BONE };
        if let Some(parent_joint) = joint.parent_id.and_then(|id| geometry.rig.joint_index(id)).and_then(|i| geometry.joints.get(i)) {
            stroke(tree, parent, view, [screen(parent_joint.world_from_joint.transform_point3(Vec3::ZERO)), origin], color, 1.8, false, "bone");
        }
        if !geometry.joints.iter().any(|child| child.parent_id == Some(joint.id)) {
            let axis = joint.world_from_joint.transform_vector3(Vec3::X).normalize_or_zero();
            let end = screen(joint.world_from_joint.transform_point3(Vec3::ZERO) + axis * 0.35);
            stroke(tree, parent, view, [origin, end], color, 1.8, true, "direction");
        }
    }
    for joint in &geometry.joints {
        let id = joint.id;
        let center = screen(joint.world_from_joint.transform_point3(Vec3::ZERO));
        if !view.contains(center.x, center.y) { continue; }
        let node = format!("{JOINT}{id}");
        let hovered = state.hovered == node;
        let active = selected == Some(id);
        let radius = if hovered { 5.0 } else { 4.0 };
        ring(tree, parent, &node, center, radius, if active { SELECTED } else { BONE }, pk::WHITE, hovered);
        if (active || hovered) && let Some(def) = geometry.rig.asset().skeleton.joints.get(geometry.rig.joint_index(id).unwrap()) {
            let tag = if active { format!("#{id} {} ({:.1}°)", def.name, joint.pose.rotation_deg) } else { format!("#{id} {}", def.name) };
            caption(tree, parent, view, center + Vec2::new(8.0, -19.0), &tag, if active { SELECTED } else { BONE });
        }
        if active && state.anim2d.auto_key && !state.is_playing && bones::slot_for(state, &app.world, entity, id).is_some() {
            let x_axis = joint.world_from_joint.transform_vector3(Vec3::X);
            let dir = Vec2::new(x_axis.x, -x_axis.y).try_normalize().unwrap_or(Vec2::X);
            let grip = center + dir * 23.0;
            stroke(tree, parent, view, [center + dir * 6.0, grip], SELECTED, 1.0, true, "rotate");
            let name = format!("{ROTATE}{id}");
            ring(tree, parent, &name, grip, 5.0, SELECTED, pk::EDITOR, state.hovered == name);
        }
    }
}

fn stroke(tree: &mut UiTree, parent: UiNodeId, view: UiRect, points: [Vec2; 2], color: [f32; 4], px: f32, dash: bool, kind: &str) {
    let name = match kind {
        "wire" => "scene_view::skin_wire",
        "direction" => "scene_view::skin_direction",
        "rotate" => "scene_view::skin_rotation_guide",
        _ => "scene_view::skin_bone",
    };
    crate::rect_tool_layout::named_stroke_segment(tree, parent, view, points, color, px, dash, name);
}

pub(crate) fn ring(tree: &mut UiTree, parent: UiNodeId, name: &str, point: Vec2, radius: f32, edge: [f32; 4], fill: [f32; 4], hovered: bool) {
    let node = tree.spawn(name, WidgetKind::Button { label: String::new(), hovered, pressed: false }, UiStyle {
        absolute_pos: Some((point - Vec2::splat(radius)).to_array()), width: Some(radius * 2.0), height: Some(radius * 2.0), overlay: true,
        fill_color: fill, border_color: edge, border_width: 1.6, corner_radius: radius, ..Default::default()
    });
    tree.add_child(parent, node);
}

pub(crate) fn caption(tree: &mut UiTree, parent: UiNodeId, view: UiRect, p: Vec2, caption: &str, color: [f32; 4]) {
    named_caption(tree, parent, view, p, caption, color, "scene_view::skin_joint_label");
}

pub(crate) fn named_caption(tree: &mut UiTree, parent: UiNodeId, view: UiRect, p: Vec2, caption: &str, color: [f32; 4], name: &str) {
    let width = (kit::measure(caption, 11.0, FontKind::Mono) + 8.0).min(view.width);
    let x = p.x.clamp(0.0, (view.width - width).max(0.0));
    let y = p.y.clamp(0.0, (view.height - 17.0).max(0.0));
    let label = kit::text(tree, name, caption, 11.0, color, FontKind::Mono, Some(width));
    tree.set_style(label, UiStyle { absolute_pos: Some([x, y]), overlay: true, fill_color: pk::EDITOR, ..tree.get(label).unwrap().style });
    tree.add_child(parent, label);
}

#[derive(Clone, Debug)]
pub(crate) struct Drag {
    slot: u32,
    joint: u32,
    tick: u32,
    entity: Entity,
    guid: me_base::AssetGuid,
    initial: JointPose2D,
    view: UiRect,
    from_world: Mat4,
    center: Vec3,
    last: f32,
    sweep: f32,
    original_selection: Option<tl::KeySelection>,
}

pub(crate) fn press(state: &mut EditorState, app: &App, id: u32, rotate: bool, view: UiRect, point: [f32; 2]) -> Option<Drag> {
    if state.is_playing { return None; }
    let entity = entity(state, &app.world)?;
    let (geometry, _) = evaluate(state, app, entity, false)?;
    let joint = geometry.joints.get(geometry.rig.joint_index(id)?)?;
    if !rotate {
        state.focus_panel = FocusPanel::Scene;
        bones::select_joint(state, &app.world, entity, id);
        return None;
    }
    if state.is_playing || state.anim2d.read_only || !state.anim2d.auto_key || state.anim2d.key_edit_drag.is_some() { return None; }
    let slot = bones::slot_for(state, &app.world, entity, id)?;
    let guid = state.anim2d.active.as_ref()?.guid;
    let center = joint.world_from_joint.transform_point3(Vec3::ZERO);
    let world_from_parent = if let Some(parent) = joint.parent_id {
        geometry.joints.get(geometry.rig.joint_index(parent)?)?.world_from_joint
    } else {
        let sprite = app.world.get::<SpriteRenderer>(entity)?;
        let flip = Vec3::new(if sprite.flip_x { -1.0 } else { 1.0 }, if sprite.flip_y { -1.0 } else { 1.0 }, 1.0);
        crate::lighting_2d_actions::transform(&app.world, entity)? * Mat4::from_scale(flip)
    };
    let from_world = world_from_parent.inverse();
    if !from_world.is_finite() { return None; }
    let mut drag = Drag { slot, joint: id, tick: state.anim2d.cursor, entity, guid, initial: joint.pose, view, from_world, center, last: 0.0, sweep: 0.0, original_selection: state.anim2d.selection };
    drag.last = drag.angle(state, point)?;
    state.anim2d.begin_key_edit_drag();
    state.anim2d.key_edit_drag.as_ref()?;
    state.focus_panel = FocusPanel::Scene;
    state.anim2d.seek(drag.tick);
    Some(drag)
}

impl Drag {
    fn angle(&self, state: &EditorState, point: [f32; 2]) -> Option<f32> {
        let world = crate::rect_tool::world_at(state, point, self.view);
        let dir = self.from_world.transform_vector3(world - Vec3::new(self.center.x, self.center.y, world.z));
        (dir.truncate().length_squared() > 1e-9).then(|| dir.y.atan2(dir.x).to_degrees())
    }

    pub(crate) fn motion(&mut self, state: &mut EditorState, app: &App, point: [f32; 2], shift: bool) {
        if state.anim2d.active.as_ref().is_none_or(|clip| clip.guid != self.guid) || bones::target(state, &app.world, self.slot) != Some(self.entity) { return; }
        let Some(now) = self.angle(state, point) else { return };
        self.sweep += shortest_angle_delta_deg(self.last, now);
        self.last = now;
        if self.sweep.abs() < 0.001 && !state.anim2d.selection.is_some_and(|key| key.tick == Some(self.tick)) { return; }
        let mut pose = self.initial;
        pose.rotation_deg += self.sweep;
        if shift { pose.rotation_deg = (pose.rotation_deg / 15.0).round() * 15.0; }
        bones::record(state, &app.world, self.slot, self.joint, self.tick, pose);
    }

    pub(crate) fn finish(self, state: &mut EditorState, accept: bool) {
        state.anim2d.finish_key_edit_drag(accept);
        if !accept { state.anim2d.selection = self.original_selection; }
    }
}
