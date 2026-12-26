use crate::{kit, state::EditorState, theme_ext::pk};
use me_app::App;
use me_ecs::Entity;
use me_render::{AuthoritativeScene, DebugViewMode, ExtractedScene, PointShadowStatus, RenderPipelineAsset};
use me_ui::{FontKind, UiNodeId, UiTree};

pub(crate) const SETTINGS: &str = "PointShadowSettingsBtn";

fn status_text(app: &App, state: &EditorState, entity: Entity) -> (String, bool) {
    use PointShadowStatus::*;
    let reason = if state.tools.frame_dbg.frozen(0) {
        "Scene frame frozen"
    } else if app.world.get_resource::<ExtractedScene>().is_some_and(|scene|
        !matches!(scene.debug_mode, DebugViewMode::Lit | DebugViewMode::ShadedWireframe))
    {
        "Switch Scene to Shaded"
    } else if state.anim2d.preview.is_some() || crate::legacy_animation::has_sampled_pose(state, app) {
        "Timeline preview active"
    } else {
        let scene = AuthoritativeScene::get(&app.world);
        let pipeline = app.world.get_resource::<RenderPipelineAsset>().unwrap_or(&scene.pipeline);
        // Allocation uses camera pose and view direction, independent of projection aspect.
        let camera = state.build_scene_camera(1.0);
        match scene.point_shadow_status(entity, &camera, pipeline.additional_light_shadows) {
            Assigned(slot) => return (format!("Slot {} assigned", slot + 1), true),
            PointDisabled => "Light override off",
            PipelineDisabled => "Local shadows off",
            NotExtracted => "Light absent from Scene",
            UploadBudget => "Local light budget",
            LowIntensity => "Intensity too low for shadows",
            RangeTooShort => "Range too short for shadows",
            OutsideDistance => "At or beyond shadow distance",
            BehindCamera => "Behind Scene camera",
            NearbyPointAssigned => "Nearby point has a slot",
            ShadowBudget => "Local shadow slots full",
            InvalidProjection => "Invalid shadow projection",
        }
    };
    (reason.into(), false)
}

pub(super) fn draw(tree: &mut UiTree, parent: UiNodeId, app: &App, state: &EditorState, entity: Entity) {
    let (status, assigned) = status_text(app, state, entity);
    for (id, label, color, font) in [
        ("PointShadowHeading", "Scene shadow plan", pk::MUTED, FontKind::SansSemibold),
        ("PointShadowStatus", &status, if assigned { pk::OK } else { pk::HI }, FontKind::Sans),
        ("PointShadowProjection", "Six-face projection", pk::MUTED, FontKind::Sans),
    ] {
        let row = kit::row(tree, format!("{id}Row"), 16.0, 0.0, [0.0, 0.0]);
        let text = kit::text_grow(tree, id, label, 11.0, color, font);
        tree.add_child(row, text);
        tree.add_child(parent, row);
    }
    let settings = kit::text_btn(tree, state, SETTINGS, None, "Shadow Settings", false, 22.0, true, false, pk::TEXT);
    tree.add_child(parent, settings);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{controls::EditorInputController, controls_ctx::find_named_rect, state::{ActiveModal, SettingsCategory}};
    use me_base::Vec3;
    use me_ecs::{LocalTransform, SceneActive, WorldTransform};
    use me_render::{PointLight, PointLightShadows};
    use me_ui::{FlexDir, UiStyle, WidgetKind};
    use winit::event::{ElementState, MouseButton};

    #[test]
    fn point_shadow_inspector_uses_scene_camera_and_opens_real_setting() {
        let mut app = crate::build_editor_shell_app(true);
        let mut state = EditorState::default();
        state.scene_is_2d = false;
        state.cam_target = Vec3::new(0.0, -2.0, 0.0);
        let entity = app.world.spawn((
            PointLight { intensity: 12.0, ..Default::default() },
            LocalTransform::from_translation(state.cam_target),
            WorldTransform::IDENTITY,
        )).id();
        app.world.resource_mut::<RenderPipelineAsset>().additional_light_shadows = true;
        app.tick_edit_only();
        assert!(status_text(&app, &state, entity).1);
        state.cam_target.x += 70.0;
        assert_eq!(status_text(&app, &state, entity), ("At or beyond shadow distance".into(), false));
        state.cam_target.x = 0.0;

        app.world.get_mut::<PointLight>(entity).unwrap().intensity = 6.0;
        app.tick_edit_only();
        assert_eq!(status_text(&app, &state, entity), ("Intensity too low for shadows".into(), false));
        app.world.get_mut::<PointLight>(entity).unwrap().intensity = 12.0;

        app.world.get_mut::<PointLight>(entity).unwrap().range = 0.1;
        app.tick_edit_only();
        assert_eq!(status_text(&app, &state, entity), ("Range too short for shadows".into(), false));
        app.world.get_mut::<PointLight>(entity).unwrap().range = PointLight::default().range;

        app.world.entity_mut(entity).insert(PointLightShadows(false));
        app.tick_edit_only();
        assert_eq!(status_text(&app, &state, entity).0, "Light override off");
        app.world.entity_mut(entity).remove::<PointLightShadows>();
        app.world.resource_mut::<RenderPipelineAsset>().additional_light_shadows = false;
        app.tick_edit_only();
        assert_eq!(status_text(&app, &state, entity).0, "Local shadows off");

        let mut tree = UiTree::new();
        let root = tree.spawn("Fixture", WidgetKind::Panel, UiStyle { direction: FlexDir::Column, width: Some(200.0), height: Some(160.0), ..Default::default() });
        tree.set_root(root);
        draw(&mut tree, root, &app, &state, entity);
        assert!(tree.iter().any(|(_, node)| node.name == "PointShadowProjection" && matches!(&node.kind, WidgetKind::Label { text, .. } if text == "Six-face projection")));
        tree.compute_layout(200.0, 160.0);
        let btn = find_named_rect(&tree, SETTINGS).unwrap();
        let [x, y] = [btn.x + btn.width * 0.5, btn.y + btn.height * 0.5];
        assert_eq!(crate::controls_ctx::hover_name(&tree, x, y), SETTINGS);
        let mut input = EditorInputController::default();
        input.handle_cursor_moved(x, y, Some(&tree), &mut state, &mut app);
        input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
        assert_eq!(state.active_modal, ActiveModal::ProjectSettings);
        assert_eq!(state.settings_category, SettingsCategory::QualityUrp);
        assert!(!app.world.resource::<RenderPipelineAsset>().additional_light_shadows);
        assert!(crate::tool_actions::handle_tool_command("UrpLocalShadowsBtn", &mut state, &mut app));
        assert!(status_text(&app, &state, entity).1);

        app.world.entity_mut(entity).insert(SceneActive(false));
        app.tick_edit_only();
        assert_eq!(status_text(&app, &state, entity).0, "Light absent from Scene");
        app.world.resource_mut::<ExtractedScene>().debug_mode = DebugViewMode::Overdraw;
        assert_eq!(status_text(&app, &state, entity).0, "Switch Scene to Shaded");
    }
}
