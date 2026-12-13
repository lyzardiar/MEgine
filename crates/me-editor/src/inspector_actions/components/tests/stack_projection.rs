use super::*;
use me_ecs::WorldTransform;
use me_render::{CameraStackMode2D, CameraStackTarget2D, ExtractedScene};
use me_ui_bridge::CanvasScreenPresentation;

#[test]
fn audit_route_camera_paste_values_rejects_invalid_stack_projection() {
    let mut app = crate::build_editor_shell_app(true);
    let mut state = EditorState::default();
    let original = Camera3D { projection: CameraProjection::Orthographic, ..Default::default() };
    let overlay = app.world.spawn((
        LocalTransform::IDENTITY, WorldTransform::IDENTITY, SceneRecordId(44421), original,
    )).id();
    let stack = CameraStack2D {
        base_layer_mask: 5,
        overlays: vec![CameraStackOverlay2D {
            camera: RuntimeEntityBinding::Entity { entity: overlay, stable_id: 44421 },
            layer_mask: 23,
        }],
        ..Default::default()
    };
    let base = app.world.spawn((
        LocalTransform::IDENTITY, WorldTransform::IDENTITY, SceneRecordId(44422), original,
        stack.clone(),
    )).id();
    let check_presentation = |app: &mut App| {
        let presentation = CanvasScreenPresentation::build(
            &mut app.world,
            &ExtractedScene::default(),
            CameraStackTarget2D {
                size: [320, 180],
                max_texture_side: 4096,
                has_depth: true,
            },
        ).unwrap();
        assert_eq!(presentation.plan.mode(), CameraStackMode2D::Stacked);
        let members = presentation.plan.members();
        assert_eq!(members.len(), 2);
        assert_eq!(members[0].entity(), Some(base));
        assert_eq!(members[0].layer_mask, 5);
        assert_eq!(members[1].entity(), Some(overlay));
        assert_eq!(members[1].layer_mask, 23);
        assert!(presentation.plan.diagnostics().is_empty());
    };
    check_presentation(&mut app);

    let before = history(&app);
    for invalid in [
        Camera3D { near: 10.0, far: 4.0, ..original },
        Camera3D { orthographic_size: 0.0, ..original },
    ] {
        // Older scene assets can contain settings that the Inspector can't enter.
        let source = app.world.spawn((LocalTransform::IDENTITY, invalid)).id();
        state.select_entity(Some(source), &app);
        press(&mut state, &mut app, "CompMenu_Camera");
        press(&mut state, &mut app, "CompCtx_Copy");
        state.close_menus();
        for owner in [base, overlay] {
            state.select_entity(Some(owner), &app);
            state.scene_dirty = false;
            press(&mut state, &mut app, "CompMenu_Camera");
            press(&mut state, &mut app, "CompCtx_Paste");
            state.close_menus();
            let warning = state.console_logs.back().unwrap();
            assert_eq!(warning.level, "WARN");
            assert!(warning.message.contains("invalid orthographic size or clip range"));
            assert_eq!(state.status_message, warning.message);
            assert_eq!(app.world.get::<Camera3D>(owner), Some(&original));
            assert_eq!(app.world.get::<CameraStack2D>(base), Some(&stack));
            assert_eq!(history(&app), before);
            assert!(!state.scene_dirty);
            check_presentation(&mut app);
        }
    }
}
