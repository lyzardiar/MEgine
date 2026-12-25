use super::*;
use me_anim::{TrackProperty2D, ik2d::Plane2D};
use me_base::{Mat4, SpriteDrawMode};
use me_ecs::{ParentEntity, SceneRecordId, World};
use me_render::{ExtractedSprite, SpriteRenderer, sprite_ik::{IkDiagnostic2D, IkEffector2D, IkFault2D, RuntimeIkTargetBinding,
    SpriteIk2D, SpriteIkReadout2D, TwoBoneIkChain2D, evaluate_sprite_ik_2d, validate_ik_chain},
    sprite_skin::{ExtractedSpriteSkin2D, SpriteRigAssets2D, SpriteSkin2D, SpriteSkinEvaluation2D, SpriteSkinPose2D}};
use me_scene::animation_2d::{AnimationPlayer2D, AnimationPose2D, AnimationValue2D};

pub(super) struct Host<'a> {
    pub entity: Entity,
    pub plane: Plane2D,
    pub chains: Vec<Chain<'a>>,
}

pub(super) struct Chain<'a> {
    pub authored: &'a TwoBoneIkChain2D,
    pub target: Option<(Entity, Mat4)>,
    pub missing: Option<u64>,
    pub animated: [Vec3; 3],
    pub final_points: [Vec3; 3],
    pub radii: [f32; 2],
    pub distance: f32,
    pub weight: f32,
}

pub(crate) fn model(app: &App, state: &EditorState, preview: Option<&AnimationPose2D>, entity: Entity) -> Option<Mat4> {
    let Some(preview) = preview else { return crate::lighting_2d_actions::transform(&app.world, entity) };
    let world = &app.world;
    let mut model = Mat4::IDENTITY;
    let mut entity = Some(entity);
    for _ in 0..=world.entities().len() {
        let Some(e) = entity else { return Some(model) };
        let mut local = *world.get::<me_ecs::LocalTransform>(e)?;
        if let Some(translation) = preview.writes().iter().rev().find_map(|write| match &write.value {
            AnimationValue2D::Translation(value) if write.channel.target == e => Some(*value),
            _ => None,
        }) { local.translation = translation; }
        if let Some((target, translation)) = super::preview_translation(state) && e == target { local.translation = translation; }
        model = Mat4::from(local.to_affine()) * model;
        entity = world.get::<ParentEntity>(e).map(|parent| parent.0);
    }
    None
}

pub(super) fn visible(app: &App, state: &EditorState, entity: Entity) -> bool {
    !state.hidden_entities.contains(&entity.to_bits()) && EditorState::is_entity_active(app, entity)
}

fn order(world: &World, entity: Entity) -> (u64, u64) {
    (world.get::<SceneRecordId>(entity).map_or(u64::MAX, |id| id.0), entity.to_bits())
}

pub(crate) fn host_for_deleted_target(state: &mut EditorState, app: &mut App, target: Entity) -> Option<Entity> {
    super::finish(state, app, false);
    let world = &app.world;
    let component = world.component_id::<SpriteIk2D>()?;
    world.archetypes().iter().filter(|a| a.contains(component)).flat_map(|a| a.entities()).map(|row| row.id())
        .filter(|&host| host != target && visible(app, state, host) && world.get::<SpriteIk2D>(host).is_some_and(|ik| {
            ik.enabled && ik.solvers.iter().any(|chain| chain.enabled
                && matches!(chain.target, RuntimeIkTargetBinding::Entity { entity, .. } if entity == target))
        })).min_by_key(|&host| order(world, host))
}

fn points(chain: &TwoBoneIkChain2D, geometry: &SpriteSkinEvaluation2D) -> Option<[Vec3; 3]> {
    let joint = |id| geometry.joints.iter().find(|joint| joint.id == id).map(|joint| joint.world_from_joint);
    let mid = joint(chain.mid_joint_id)?;
    let tip = match chain.effector {
        IkEffector2D::Joint { tip_joint_id } => joint(tip_joint_id)?.w_axis.truncate(),
        IkEffector2D::LocalOffset { offset: [x, y] } => mid.transform_point3(Vec3::new(x, y, 0.0)),
    };
    Some([joint(chain.root_joint_id)?.w_axis.truncate(), mid.w_axis.truncate(), tip])
}

pub(crate) fn preview_target(app: &App, state: &EditorState, preview: Option<&AnimationPose2D>, binding: RuntimeIkTargetBinding) -> Result<Option<Mat4>, IkFault2D> {
    let target = match binding {
        RuntimeIkTargetBinding::Entity { entity, .. } => entity,
        RuntimeIkTargetBinding::Unassigned => return Ok(None),
        RuntimeIkTargetBinding::Missing(_) => return Err(IkFault2D::TargetMissing),
    };
    if app.world.get::<me_ecs::WorldTransform>(target).is_none() { return Err(IkFault2D::TargetMissing); }
    if !EditorState::is_entity_active(app, target) { return Ok(None); }
    model(app, state, preview, target).map(Some).ok_or(IkFault2D::TargetMissing)
}

pub(crate) fn animated_pose(world: &World, entity: Entity, preview: Option<&AnimationPose2D>) -> SpriteSkinPose2D {
    let mut animated = world.get::<SpriteSkinPose2D>(entity).cloned().unwrap_or_default();
    if let Some(preview) = preview {
        for write in preview.writes().iter().filter(|write| write.channel.target == entity) {
            if let (TrackProperty2D::BonePose2D(joint), AnimationValue2D::BonePose2D(pose)) = (&write.channel.property, &write.value) {
                animated.overrides.insert(*joint, *pose);
            }
        }
    }
    animated
}

pub(super) fn collect<'a>(app: &'a App, state: &EditorState, preview: Option<&AnimationPose2D>) -> Vec<Host<'a>> {
    let Some(selected) = state.selected else { return Vec::new() };
    let world = &app.world;
    let Some(component) = world.component_id::<SpriteIk2D>() else { return Vec::new() };
    let mut related = vec![selected];
    if let Some(player) = world.get::<AnimationPlayer2D>(selected) {
        related.extend(player.bindings().values().filter_map(|binding| binding.target(world)));
    }
    let mut hosts: Vec<_> = world.archetypes().iter().filter(|a| a.contains(component)).flat_map(|a| a.entities())
        .map(|row| row.id()).filter_map(|entity| {
            let ik = world.get::<SpriteIk2D>(entity).filter(|ik| ik.enabled)?;
            let flags: Vec<_> = ik.solvers.iter().take(me_render::sprite_ik::MAX_IK_SOLVERS_PER_SKIN).filter(|chain| chain.enabled)
                .filter(|chain| related.contains(&entity) || chain.target.resolve_target(world).is_some_and(|target| related.contains(&target))).collect();
            (!flags.is_empty() && visible(app, state, entity)).then_some((entity, ik, flags))
        }).collect();
    hosts.sort_by_key(|(entity, _, _)| order(world, *entity));
    hosts.into_iter().filter_map(|(entity, ik, flags)| {
        let skin = world.get::<SpriteSkin2D>(entity).filter(|skin| skin.enabled && skin.shared_member.is_none())?;
        let rig = world.get_resource::<SpriteRigAssets2D>()?.resolve(skin).ok()?;
        let sprite = world.get::<SpriteRenderer>(entity).filter(|sprite| sprite.enabled && sprite.draw_mode == SpriteDrawMode::Simple)?;
        let model = model(app, state, preview, entity).filter(Mat4::is_finite)?;
        let animated = animated_pose(world, entity, preview);
        let sampled;
        let readout = if preview.is_some() {
            sampled = evaluate_sprite_ik_2d(rig, ik, sprite, model, Some(&animated), |binding| preview_target(app, state, preview, binding));
            &sampled
        } else {
            world.get::<SpriteIkReadout2D>(entity)?
        };
        let flip = |flipped| if flipped { -1.0 } else { 1.0 };
        let plane = Plane2D::from(model * Mat4::from_scale(Vec3::new(flip(sprite.flip_x), flip(sprite.flip_y), 1.0)));
        plane.inverse_vector(Vec2::X)?;
        let geometry = |pose: &SpriteSkinPose2D| ExtractedSprite { entity, sort_key: Default::default(), sprite_guid: sprite.sprite_guid,
            sprite_path: String::new(), sprite_slice_id: sprite.sprite_slice_id, draw_mode: sprite.draw_mode, tile_mode: sprite.tile_mode, adaptive_threshold: sprite.adaptive_threshold, size: sprite.size,
            missing_texture: false, light_mode: sprite.light_mode, normal_scale: 0.0, model, color: sprite.color, flip_x: sprite.flip_x, flip_y: sprite.flip_y,
            skin: Some(ExtractedSpriteSkin2D { rig: rig.clone(), pose: pose.clone(), shared: None }) }.evaluate_skin(Default::default());
        let base = geometry(&animated)?;
        let solved = readout.pose().and_then(geometry);
        let chains = flags.into_iter().filter_map(|chain| {
            validate_ik_chain(rig, chain).ok()?;
            let missing = if readout.diagnostics.contains(&IkDiagnostic2D { fault: IkFault2D::TargetMissing, chain_id: Some(chain.id), joint_id: None }) {
                match chain.target { RuntimeIkTargetBinding::Entity { stable_id, .. } | RuntimeIkTargetBinding::Missing(stable_id) => Some(stable_id), _ => None }
            } else { None };
            if readout.diagnostics.iter().any(|d| d.chain_id == Some(chain.id) && matches!(d.fault, IkFault2D::ZeroLengthBone | IkFault2D::DegenerateTransform)) { return None; }
            let target = chain.target.resolve_target(world).filter(|&target| visible(app, state, target))
                .and_then(|target| Some((target, self::model(app, state, preview, target).filter(Mat4::is_finite)?)));
            if target.is_none() && missing.is_none() { return None; }
            let animated = points(chain, &base)?;
            let final_points = points(chain, solved.as_ref().unwrap_or(&base))?;
            let a = plane.inverse_vector((animated[1] - animated[0]).truncate())?.length();
            let b = plane.inverse_vector((animated[2] - animated[1]).truncate())?.length();
            if a < me_anim::ik2d::IK_BONE_EPS || b < me_anim::ik2d::IK_BONE_EPS { return None; }
            let distance = target.and_then(|(_, target)| plane.inverse_vector((target.w_axis.truncate() - final_points[0]).truncate()))
                .map_or(0.0, Vec2::length);
            let weight = |value: f32| if value.is_finite() { value.clamp(0.0, 1.0) } else { 1.0 };
            Some(Chain { authored: chain, target, missing, animated, final_points, radii: [a + b, (a - b).abs()], distance,
                weight: weight(ik.weight) * weight(chain.weight) })
        }).collect();
        Some(Host { entity, plane, chains })
    }).collect()
}
