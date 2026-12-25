use super::*;
use crate::game_input::sync_game_view;
use crate::theme_ext::GameAspect;
use me_base::Quat;
use me_ecs::{LocalTransform, ParentEntity};
use me_render::{CameraClearFlags, PixelPerfectCamera2D};
use me_ui::UiRect;

fn scene() -> (App, EditorState, Entity) {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    state.new_2d_scene(&mut app);
    state.show_gizmos = true;
    let camera = state.selected.unwrap();
    (app, state, camera)
}

fn slot([width, height]: [f32; 2]) -> UiRect {
    UiRect { width, height, ..Default::default() }
}

fn close(left: f32, right: f32) {
    assert!((left - right).abs() <= 2e-3 * right.abs().max(1.0), "{left} != {right}");
}

fn dimensions(corners: [Vec3; 4]) -> [f32; 2] {
    [corners[1].distance(corners[0]), corners[3].distance(corners[0])]
}

#[test]
fn selected_perspective_parented_camera_uses_live_game_frustum_after_aspect_changes() {
    let (mut app, mut state, camera) = scene();
    state.scene_is_2d = false;
    let parent = app.world.spawn((
        LocalTransform::from_trs(Vec3::new(-5.0, 1.0, 4.0), Quat::from_rotation_y(0.5), Vec3::new(2.0, 5.0, 3.0)),
        WorldTransform::IDENTITY,
    )).id();
    app.world.entity_mut(camera).insert((
        ParentEntity(parent),
        Camera3D { projection: CameraProjection::Perspective, near: 0.4, far: 32.0, fov_y_degrees: 65.0, ..Camera3D::default() },
    ));
    for size in [[1280.0, 720.0], [405.0, 720.0], [851.0, 559.0]] {
        let (_, game) = sync_game_view(&mut app, &state, slot(size));
        let frame = app.world.resource::<GameCameraFrame>().frame.unwrap();
        assert_eq!(frame.entity, Some(camera));
        let guides = build(&app, &state, Some(camera));
        assert!(guides.outline.is_none());
        let [near, far] = guides.frustum.unwrap();
        let [width, height] = dimensions(near);
        close(width / height, size[0] / size[1]);
        close(height, 2.0 * 0.4 * 32.5f32.to_radians().tan());
        close((near[0] - frame.position).dot(frame.forward), 0.4);
        close((far[0] - frame.position).dot(frame.forward), 32.0);
        let clip = frame.target_view_proj() * near[0].extend(1.0);
        close(clip.x / clip.w, -1.0);
        close(clip.y / clip.w, -1.0);
        assert_eq!(frame.visible_rect[2..], game.viewport.target_size);
    }
}

#[test]
fn ordinary_orthographic_camera_preserves_size_and_scene_rect_tools_keep_outline() {
    let (mut app, mut state, camera) = scene();
    app.world.entity_mut(camera).insert(Camera3D {
        projection: CameraProjection::Orthographic,
        orthographic_size: 4.0,
        near: 0.5,
        far: 30.0,
        clear_flags: CameraClearFlags::SolidColor,
        ..Camera3D::default()
    });
    sync_game_view(&mut app, &state, slot([450.0, 800.0]));
    state.scene_is_2d = false;
    let [near, far] = build(&app, &state, Some(camera)).frustum.unwrap();
    let [width, height] = dimensions(near);
    close(width, 4.5);
    close(height, 8.0);
    close(dimensions(far)[0], width);
    close(dimensions(far)[1], height);
    state.scene_is_2d = true;
    state.rect_tool = true;
    let overlay = crate::viewport_scene::overlay_cfg(&app, &state);
    assert!(!overlay.show_gizmos);
    assert!(overlay.camera_frame.is_some() && overlay.camera_frustum.is_none());
    assert!(build(&app, &state, None).outline.is_some());

    state.show_gizmos = false;
    assert!(build(&app, &state, Some(camera)).outline.is_none());
}

#[test]
fn cropped_pixel_perfect_guide_matches_visible_game_pixels() {
    let (mut app, state, camera) = scene();
    app.world.entity_mut(camera).insert(Camera3D {
        projection: CameraProjection::Orthographic,
        clear_flags: CameraClearFlags::SolidColor,
        pixel_perfect_2d: Some(PixelPerfectCamera2D { reference_resolution: [640, 360], assets_pixels_per_unit: 32 }),
        ..Camera3D::default()
    });
    sync_game_view(&mut app, &state, slot([320.0, 480.0]));
    let frame = app.world.resource::<GameCameraFrame>().frame.unwrap();
    assert_eq!(frame.visible_rect, [0, 60, 320, 360]);
    assert_eq!(frame.projection_rect, [-160, 60, 640, 360]);
    let outline = build(&app, &state, Some(camera)).outline.unwrap();
    let [width, height] = dimensions(outline);
    close(width, 320.0 / 32.0);
    close(height, 360.0 / 32.0);
}

#[test]
fn render_texture_guide_uses_published_producer_frame_and_never_the_game_slot() {
    let (mut app, mut state, camera) = scene();
    state.scene_is_2d = false;
    sync_game_view(&mut app, &state, slot([1280.0, 720.0]));
    app.world.entity_mut(camera).insert(CameraTargetTexture::default());
    assert!(build(&app, &state, Some(camera)).frustum.is_none());

    let pose = WorldTransform::from_affine(LocalTransform::from_translation(Vec3::new(4.0, 7.0, 10.0)).to_affine());
    let extracted = ExtractedCamera::from_component(&Camera3D {
        projection: CameraProjection::Orthographic,
        orthographic_size: 2.0,
        ..Camera3D::default()
    }, &pose, 2.0, None);
    for size in [[200, 100], [100, 200]] {
        let mut textures = RenderTextureFrameState::new(1);
        textures.set_camera_frame(camera, FrameCamera::from_extracted(extracted, Some(camera), size, 4096, false).unwrap());
        app.world.insert_resource(textures);
        let [near, _] = build(&app, &state, Some(camera)).frustum.unwrap();
        let [width, height] = dimensions(near);
        close(width / height, size[0] as f32 / size[1] as f32);
        close(((near[0] + near[2]) * 0.5).x, 4.0);
    }
}

#[test]
fn no_live_game_slot_uses_the_configured_aspect_for_the_preview() {
    let (mut app, mut state, camera) = scene();
    state.scene_is_2d = false;
    state.game_aspect = GameAspect::Ratio9x16;
    let [near, _] = build(&app, &state, Some(camera)).frustum.unwrap();
    let [width, height] = dimensions(near);
    close(width / height, 9.0 / 16.0);
    app.world.entity_mut(camera).insert(me_render::VirtualCamera2D::default());
    assert!(build(&app, &state, Some(camera)).frustum.is_none());
    app.world.get_mut::<me_render::VirtualCamera2D>(camera).unwrap().enabled = false;
    assert_eq!(build(&app, &state, Some(camera)).frustum.unwrap()[0], near);
}


#[test]
fn selected_camera_stack_overlay_uses_its_own_presented_frame() {
    use me_render::{CameraStack2D, CameraStackOverlay2D, RuntimeEntityBinding};

    let (mut app, state, base) = scene();
    let overlay = app.world.spawn((
        Camera3D {
            projection: CameraProjection::Orthographic,
            orthographic_size: 2.5,
            clear_flags: CameraClearFlags::SolidColor,
            ..Camera3D::default()
        },
        LocalTransform::from_translation(Vec3::new(3.0, 5.0, 9.0)),
        WorldTransform::IDENTITY,
    )).id();
    app.world.entity_mut(overlay).insert(me_ecs::SceneRecordId(overlay.to_bits()));
    app.world.entity_mut(base).insert(CameraStack2D {
        overlays: vec![CameraStackOverlay2D {
            camera: RuntimeEntityBinding::Entity { entity: overlay, stable_id: overlay.to_bits() },
            layer_mask: u32::MAX,
        }],
        ..Default::default()
    });
    sync_game_view(&mut app, &state, slot([600.0, 800.0]));
    let frame = app.world.resource::<GameScreenPlan>().0.as_ref().unwrap().plan.members()
        .iter().find(|member| member.entity() == Some(overlay)).unwrap().frame.unwrap();
    assert_eq!(camera_for_entity(&app.world, &state, overlay), Some(frame));
    let outline = build(&app, &state, Some(overlay)).outline.unwrap();
    let center = (outline[0] + outline[2]) * 0.5;
    close(center.x, 3.0);
    close(center.y, 5.0);
    close(dimensions(outline)[1], 5.0);
}
