use super::*;
use crate::animation_2d::{AnimationAssets2D, AnimationDriver2D, AnimationPlayer2D, AnimationPlugin2D, AnimationRuntime2D, RuntimeAnimationTarget2D};
use me_app::{App, CorePlugin};
use me_asset::sprite_rig::SpriteRig2DAsset;
use me_base::{AssetGuid, Vec3};

const BADGE: SpritePartSlot2D = SpritePartSlot2D { group_root_id: 7, category_id: 10 };
const SLEEVE: SpritePartSlot2D = SpritePartSlot2D { group_root_id: 7, category_id: 20 };

fn fixture_part(slice: u32) -> Part {
    let mut asset: SpriteRig2DAsset = ron::from_str(include_str!("../../../../assets/sprite-skinning-2d/Rigs/TwoJointArm.spriterig.ron")).unwrap();
    asset.mesh.source_sprite_slice_id = slice;
    if slice == 6 {
        asset.mesh.reference_size_px[1] *= 2;
        for vertex in &mut asset.mesh.vertices { vertex.pos_px[1] *= 2.0; }
    }
    let sprite = SpriteReference { guid: Some(asset.mesh.source_sprite_guid), path: asset.mesh.source_sprite_path.clone(), slice_id: slice };
    Part { rig: ResolvedSpriteRig2D::from_shared_part(asset).unwrap(), sprite, bind_origin: [1.0, 0.0] }
}

fn member(world: &mut World, root: Entity, slot: SpritePartSlot2D, id: u64, part_id: u32) -> Entity {
    world.spawn((SceneRecordId(id), ParentEntity(root), SpriteRenderer::default(), SpriteSkin2D {
        shared_member: Some(me_render::sprite_skin::SpritePartMember2D { group_root_id: slot.group_root_id, category_id: slot.category_id, part_id }),
        ..Default::default()
    })).id()
}

fn fixture() -> (App, Entity, Entity, Entity, AssetGuid) {
    let mut app = App::new();
    app.add_plugin(CorePlugin).add_plugin(me_render::RenderPlugin).add_plugin(AnimationPlugin2D);
    let guid = AssetGuid::from_hash(b"shared test catalog");
    let root = app.world.spawn((SceneRecordId(7), SharedSpriteSkeleton2D { library_guid: guid, library_path: String::new() })).id();
    let badge = member(&mut app.world, root, BADGE, 8, 101);
    let sleeve = member(&mut app.world, root, SLEEVE, 9, 201);
    (app, root, badge, sleeve, guid)
}

fn load(world: &mut World, guid: AssetGuid) {
    let badge = fixture_part(5);
    let bind_poses = badge.rig.asset().skeleton.joints.iter().map(|joint| (joint.id, joint.bind_pose)).collect();
    SpritePartRuntime2D::load_with(world, true, None, |_| BTreeMap::from([(guid, Ok(Arc::new(Catalog {
        bind_poses,
        parts: BTreeMap::from([
            (10, BTreeMap::from([(101, Ok(badge))])),
            (20, BTreeMap::from([(201, Ok(fixture_part(5))), (202, Ok(fixture_part(6))),
                (203, Err(SpritePartFault2D::BoneAssetMismatch)), (204, Err(SpritePartFault2D::MissingSlice("test slice".into()))),
                (205, Err(SpritePartFault2D::InvalidWeights("test weight".into())))])),
        ]),
    })))]));
}

#[test]
fn sprite_part_fixed_queue_freezes_until_step_and_deduplicates_rejections() {
    let (mut app, root, badge, sleeve, guid) = fixture();
    load(&mut app.world, guid);
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let path = "assets/sprite-skinning-2d/Animations/ArmBend.anim2d.ron";
    let meta = me_asset::AssetMeta::read(&project.join(path), path, me_asset::ImporterKind::Animation2DClip).unwrap();
    let mut player = AnimationPlayer2D::default();
    player.driver = AnimationDriver2D::Timeline(me_anim::anim2d::ClipRef { guid: meta.guid, path: path.into() });
    player.set_binding(1, Some(RuntimeAnimationTarget2D::bind(root)));
    app.world.entity_mut(root).insert(player);
    let assets = AnimationAssets2D::load(&mut app.world, &project).unwrap();
    AnimationRuntime2D::begin(&mut app.world, assets);
    assert_eq!(app.world.resource::<SpritePartRuntime2D>().matrix_evaluations(7), Some(1));
    for _ in 0..14 { app.tick_fixed_once(); }
    for (category, part) in [(20, 202), (20, 101), (20, 201), (20, 202), (20, 202), (20, 101), (10, 101), (99, 101)] {
        assert!(SpritePartRuntime2D::enqueue(&mut app.world, 7, category, part));
    }
    AnimationRuntime2D::refresh(&mut app.world);
    let runtime = app.world.resource::<SpritePartRuntime2D>();
    assert_eq!(runtime.status(SLEEVE).unwrap().pending_part_id, Some(101));
    assert_eq!(runtime.frame(SLEEVE).unwrap().part_id, 201);
    assert!(runtime.rejections().is_empty());

    assert_eq!(app.world.resource::<AnimationRuntime2D>().frame(root).unwrap().tick, Some(14.0));
    app.tick_fixed_once();
    let runtime = app.world.resource::<SpritePartRuntime2D>();
    assert_eq!(runtime.matrix_evaluations(7), Some(16));
    assert_eq!(runtime.frame(BADGE).unwrap().part_id, 101);
    assert_eq!(runtime.frame(SLEEVE).unwrap().sprite.slice_id, 6);
    assert_eq!(runtime.rejections().iter().map(|item| item.reason.clone()).collect::<Vec<_>>(), [SpritePartFault2D::UnknownPart, SpritePartFault2D::UnknownCategory]);
    let draw = |entity| &app.world.get::<SharedSpriteDraw2D>(entity).unwrap().0;
    assert!(Arc::ptr_eq(&draw(badge).shared.as_ref().unwrap().matrices, &draw(sleeve).shared.as_ref().unwrap().matrices));
    let scene = app.world.resource::<me_render::ExtractedScene>();
    let sleeve_draw = scene.sprites.iter().find(|item| item.entity == sleeve).unwrap();
    let geometry = sleeve_draw.evaluate_skin(me_render::SpriteTexture { texture_size: [16; 2], rect_px: [0, 0, 16, 16], pivot: [0.0, 0.5],
        pixels_per_unit: 8.0, ..Default::default() }).unwrap();
    let sin45 = std::f32::consts::FRAC_1_SQRT_2;
    assert!(geometry.vertices[2].world_position.distance(Vec3::new(1.0 + sin45, 3.0 * sin45, 0.0)) < 0.001);
    assert_eq!(sleeve_draw.sprite_slice_id, 6);
    assert_eq!(geometry.vertices[2].uv_norm, [1.0, 0.0]);
    for invalid in [101, 203, 204, 205] { assert!(SpritePartRuntime2D::enqueue(&mut app.world, 7, 20, invalid)); }
    app.tick_fixed_once();
    let runtime = app.world.resource::<SpritePartRuntime2D>();
    assert_eq!(runtime.frame(SLEEVE).unwrap().part_id, 202);
    assert_eq!(runtime.rejections().len(), 5);
    assert!(SpritePartRuntime2D::enqueue(&mut app.world, 7, 20, 201));
    AnimationRuntime2D::stop(&mut app.world);
    let runtime = app.world.resource::<SpritePartRuntime2D>();
    assert_eq!(runtime.status(SLEEVE).unwrap().pending_part_id, None);
    assert_eq!(runtime.frame(SLEEVE).unwrap().part_id, 201);
    assert!(runtime.rejections().is_empty());
}

#[test]
fn sprite_part_requests_from_fixed_callbacks_wait_for_next_step() {
    let (mut app, _, _, _, guid) = fixture();
    load(&mut app.world, guid);
    AnimationRuntime2D::begin(&mut app.world, AnimationAssets2D::default());
    let mut queued = false;
    app.add_systems(me_app::Stage::FixedUpdate, (move |world: &mut World| {
        if !std::mem::replace(&mut queued, true) { assert!(SpritePartRuntime2D::enqueue(world, 7, 20, 202)); }
    }).in_set(me_script::ScriptFixedUpdate));

    app.tick_fixed_once();
    let runtime = app.world.resource::<SpritePartRuntime2D>();
    assert_eq!(runtime.frame(SLEEVE).unwrap().part_id, 201);
    assert_eq!(runtime.status(SLEEVE).unwrap().pending_part_id, Some(202));
    app.tick_fixed_once();
    assert_eq!(app.world.resource::<SpritePartRuntime2D>().frame(SLEEVE).unwrap().part_id, 202);
}

#[test]
fn sprite_part_invalid_author_member_draws_own_sprite_and_leaves_other_member_skinned() {
    let (mut app, root, badge, sleeve, guid) = fixture();
    app.world.get_mut::<SpriteSkin2D>(sleeve).unwrap().shared_member.as_mut().unwrap().part_id = 203;
    let fallback = AssetGuid::from_hash(b"fallback");
    let mut sprite = app.world.get_mut::<SpriteRenderer>(sleeve).unwrap();
    sprite.sprite_guid = Some(fallback);
    sprite.sprite_slice_id = 17;
    sprite.flip_x = true;
    sprite.color = [0.25, 0.5, 0.75, 1.0];
    sprite.order_in_layer = 12;
    load(&mut app.world, guid);
    app.tick_edit_only();
    let scene = app.world.resource::<me_render::ExtractedScene>();
    let draw = scene.sprites.iter().find(|item| item.entity == sleeve).unwrap();
    assert_eq!((draw.sprite_guid, draw.sprite_slice_id, draw.sort_key.1), (Some(fallback), 17, 12));
    assert!(draw.flip_x && draw.skin.is_none());
    assert_eq!(draw.color, [0.25, 0.5, 0.75, 1.0]);
    assert!(app.world.get::<SharedSpriteDraw2D>(badge).is_some());
    assert_eq!(app.world.resource::<SpritePartRuntime2D>().binding_faults()[0].reason, SpritePartFault2D::BoneAssetMismatch);

    let duplicate = member(&mut app.world, root, SLEEVE, 11, 201);
    load(&mut app.world, guid);
    assert!(app.world.get::<SharedSpriteDraw2D>(duplicate).is_none());
    let runtime = app.world.resource::<SpritePartRuntime2D>();
    assert_eq!(runtime.binding_faults().len(), 2);
    assert!(runtime.binding_faults().iter().all(|fault| fault.reason == SpritePartFault2D::DuplicateCategory));
}

#[test]
fn sprite_part_tracks_keep_color_and_deduplicate_ignored_member_drivers() {
    use crate::animation_2d::{AnimationFaultKind2D, sample_animation_preview_2d};
    use me_anim::anim2d::{AnimationClip2D, Key2D, SpriteFrameRef, Track2D, TrackKind2D, TrackProperty2D};

    let (mut app, root, _, sleeve, guid) = fixture();
    load(&mut app.world, guid);
    let (mut clip, _) = AnimationClip2D::from_ron(include_str!("../../../../assets/sprite-skinning-2d/Animations/ArmBend.anim2d.ron")).unwrap();
    for mut track in clip.tracks.clone() {
        track.slot = 2;
        clip.tracks.push(track);
    }
    let missing = SpriteFrameRef { sprite_guid: AssetGuid::from_hash(b"ignored source"), sprite_path: String::new(), sprite_slice_id: 9 };
    clip.tracks.push(Track2D { slot: 2, kind: TrackKind2D::SpriteFrame { keys: vec![Key2D { tick: 0, value: missing }] } });
    clip.tracks.push(Track2D { slot: 2, kind: TrackKind2D::SpriteRgb { interpolation: me_anim::CurveInterpMode::Linear,
        keys: vec![Key2D { tick: 0, value: [0.25, 0.5, 0.75] }] } });
    let mut player = AnimationPlayer2D::default();
    player.set_binding(1, Some(RuntimeAnimationTarget2D::bind(root)));
    player.set_binding(2, Some(RuntimeAnimationTarget2D::bind(sleeve)));
    app.world.entity_mut(root).insert(player);

    let pose = sample_animation_preview_2d(&app.world, root, guid, &clip, 15.0, &Default::default());
    assert_eq!(pose.diagnostics().len(), 2);
    assert!(pose.diagnostics().iter().all(|item| item.key.kind == AnimationFaultKind2D::SharedSpriteTrackIgnored));
    let member_writes: Vec<_> = pose.writes().iter().filter(|write| write.channel.target == sleeve).map(|write| write.channel.property).collect();
    assert_eq!(member_writes, [TrackProperty2D::SpriteRgb]);
    assert_eq!(pose.writes().iter().filter(|write| write.channel.target == root).count(), 2);
}
