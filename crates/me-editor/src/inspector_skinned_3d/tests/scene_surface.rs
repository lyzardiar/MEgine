use super::*;
use crate::{lod_viewport::LodScenePreviewMode, theme_ext::build_ide_theme, workspace::build_editor_ui_tree};
use me_base::Vec3;
use me_ecs::{ParentEntity, SceneRecordId};
use me_gpu::{GpuDevice, GpuDeviceConfig, wgpu};
use me_render::{LodGroup, LodMemberRef};

#[test]
fn audit_route_scene_right_click_creates_cube_on_current_lod_or_posed_skin() {
    let project = stage();
    let path = model(project.path(), "Surface", 1.0);
    let source = ModelSource::from_file(project.path(), &path).unwrap();
    let mut state = EditorState::for_project(project.path().into(), project.path().join("assets"));
    let mut app = crate::build_editor_app(true);
    let mut input = EditorInputController::default();
    let gpu = GpuDevice::new_headless(GpuDeviceConfig::default()).expect("GPU adapter");
    let mut renderer = SceneRenderer::new(gpu, wgpu::TextureFormat::Rgba8UnormSrgb);
    state.new_2d_scene(&mut app);
    state.scene_is_2d = false;
    state.scene_is_iso = false;
    state.show_gizmos = false;
    state.set_rect_tool(false);
    state.cam_yaw = 0.0;
    state.cam_pitch = 0.0;
    let target = Vec3::new(20.0, 0.0, 0.0);
    state.cam_target = target;

    let group = app.world.spawn((
        SceneName("Surface LOD".into()), SceneRecordId(900), LocalTransform::from_translation(target),
        WorldTransform::IDENTITY,
    )).id();
    let mut lod = LodGroup { local_diameter: 8.0, ..Default::default() };
    let [front, back] = [(0, 3.0), (1, -1.0)].map(|(level, depth)| {
        let stable_id = 901 + level as u64;
        let entity = app.world.spawn((
            SceneName(format!("LOD{level}")), ParentEntity(group), SceneRecordId(stable_id),
            LocalTransform::from_translation(Vec3::Z * depth), WorldTransform::IDENTITY,
            MeshRenderer { mesh_id: 5, ..Default::default() },
        )).id();
        lod.levels[level].members.push(LodMemberRef::Resolved { entity, stable_id });
        entity
    });
    app.world.entity_mut(group).insert(lod);
    // The ray misses the entire bind-pose triangle. Move translates its joint
    // by +0.75 on X, putting the ray strictly inside it, between the two quads.
    let mut binding = SerializedSkinnedMesh3D {
        model_path: source.relative, clip_name: "Move".into(), ..Default::default()
    };
    let skin = app.world.spawn((
        SceneName("Surface".into()), SceneRecordId(903), MeshRenderer::default(),
        SkinnedMesh3D::from(&binding), WorldTransform::IDENTITY,
        LocalTransform::from_translation(target + Vec3::new(-1.125, -0.25, 2.0)),
    )).id();
    state.sync_skinning_3d(&mut app, Some(&mut renderer));
    app.tick_edit_only();
    let theme = build_ide_theme();
    for (time, level, expected, z) in [(0.0, 1, back, -1.0), (0.75, 1, skin, 2.0), (0.75, 0, front, 3.0)] {
        binding.initial_time = time;
        state.edit_skinned_mesh_3d(&mut app, Some(&mut renderer), skin, binding.clone(), "Scrub Skin Initial Time").unwrap();
        let offset = app.world.get::<SkinMatrices>(skin).unwrap().palette[0].cols[3][0];
        assert!((offset - time).abs() < 1e-5);
        state.select_entity(Some(group), &app);
        assert!(state.set_lod_scene_preview(&app, group, LodScenePreviewMode::Level(level)));
        let before = app.world.resource::<TransactionLog>().undo_len();
        let point = target + Vec3::Z * z;
        for (id, button) in [
            ("scene_view", MouseButton::Right),
            ("MenuSub_scene-create", MouseButton::Left),
            ("CreateCubeBtn", MouseButton::Left),
        ] {
            let tree = build_editor_ui_tree(&theme, &mut app, &state, 1600.0, 1000.0);
            let r = rect(&tree, id);
            input.handle_cursor_moved(r.x + r.width * 0.5, r.y + r.height * 0.5, Some(&tree), &mut state, &mut app);
            for phase in [ElementState::Pressed, ElementState::Released] {
                input.handle_mouse_button(button, phase, &tree, &mut state, &mut app, Some(&mut renderer));
            }
            if button == MouseButton::Right {
                assert_eq!(state.open_menu, OpenMenu::SceneContext);
                let (entity, hit) = state.scene_ctx_hit.expect("surface under cursor");
                assert_eq!(entity, expected, "time {time}, LOD{level}");
                assert!(hit.abs_diff_eq(point, 0.0002), "{hit:?} != {point:?}");
                assert_eq!(state.selected, Some(group));
            }
        }
        let cube = state.selected.unwrap();
        assert_eq!(app.world.get::<MeshRenderer>(cube).unwrap().mesh_id, 0);
        let position = app.world.get::<WorldTransform>(cube).unwrap().translation();
        assert!(position.abs_diff_eq(point + Vec3::Y * 0.5, 0.0002), "{position:?}");
        assert!(state.scene_ctx_hit.is_none());
        assert_eq!(app.world.resource::<TransactionLog>().undo_len(), before + 1);
        state.undo(&mut app).unwrap();
        assert!(app.world.get_entity(cube).is_err());
    }
}
