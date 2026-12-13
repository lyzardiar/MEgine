use super::*;
use crate::{inspector_particle_2d as particles, inspector_particle_3d as particles_3d};
use me_render::{CameraFollow2D, CameraFollowBoundsShape};
use me_vfx::{ParticleSystem2D, ParticleSystem3D, ParticleTrails2D};

fn draft_prompt(editor: &Editor) {
    assert_eq!(editor.state.active_modal, ActiveModal::SceneLeave);
    assert_eq!(title(&editor.state), "Unapplied Inspector Changes");
    assert!(editor.state.window_action.is_none());
}

#[test]
fn saved_polygon_draft_survives_cancel_failed_load_and_direct_replacement() {
    let mut editor = Editor::dirty();
    editor.action("CreateCameraFollow2DBtn");
    let camera = editor.state.selected.unwrap();
    let mut original = editor.app.world.get::<CameraFollow2D>(camera).unwrap().clone();
    original.bounds_shape = CameraFollowBoundsShape::ConvexPolygon;
    original.bounds_vertices = vec![[-2., -2.], [2., -2.], [2., 2.], [-2., 2.]];
    editor.app.world.entity_mut(camera).insert(original.clone());
    editor.action("CamFollow2DPolygonVertex:0:X");
    assert!(editor.state.camera_follow.polygon.is_some());
    assert!(inspector_draft(&editor.state, &editor.app).is_none());
    editor.state.numeric_draft = "-3".into();
    let depth = editor.history();
    editor.action("SaveSceneBtn");
    let path = editor.state.active_scene_path.clone().unwrap();
    assert!(!editor.state.scene_dirty);
    let bytes = fs::read(&path).unwrap();

    editor.exit();
    editor.exit();
    draft_prompt(&editor);
    editor.key(KeyCode::KeyS, ModifiersState::CONTROL);
    draft_prompt(&editor);
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert_eq!(editor.state.active_modal, ActiveModal::None);
    assert!(editor.state.window_action.is_none());

    request(Action::Open(path.with_file_name("missing.mscene.ron")), &mut editor.state, &mut editor.app, None);
    draft_prompt(&editor);
    editor.click("SceneLeaveDiscard");
    assert_eq!(editor.state.active_modal, ActiveModal::None);
    assert!(editor.state.open_scene_document(&path, &mut editor.app).is_err());
    editor.state.reset_default_scene(&mut editor.app);
    editor.state.new_2d_scene(&mut editor.app);
    assert_eq!(editor.state.selected, Some(camera));
    assert_eq!(editor.history(), depth);
    assert_eq!(editor.app.world.get::<CameraFollow2D>(camera), Some(&original));
    assert_eq!(editor.state.camera_follow.polygon.as_ref().unwrap().points(&editor.state)[0][0], -3.0);
    assert_eq!(fs::read(&path).unwrap(), bytes);

    editor.action("CamFollow2DPolygonApply");
    assert!(editor.state.scene_dirty && editor.state.camera_follow.polygon.is_none());
    assert_eq!(editor.history(), depth + 1);
    assert_eq!(editor.app.world.get::<CameraFollow2D>(camera).unwrap().bounds_vertices[0][0], -3.0);
    editor.exit();
    assert_eq!(title(&editor.state), "Unsaved Scene Changes");
}

#[test]
fn particle_key_text_and_trail_gradient_survive_followup_cancel_and_save() {
    let mut editor = Editor::dirty();
    let entity = editor.state.selected.unwrap();
    let original = ParticleSystem2D { trails: Some(ParticleTrails2D::default()), ..Default::default() };
    editor.app.world.entity_mut(entity).insert(original.clone());
    editor.action("Particle2DSizeCurve");
    editor.action("Particle2DCurveNext");
    editor.action("Particle2DField_key.multiplier");
    assert!(particles::curve_open(&editor.state) && !particles::curve_changed(&editor.state));
    editor.state.numeric_draft = "-".into();
    editor.action("New2DSceneBtn");
    draft_prompt(&editor);
    editor.click("SceneLeaveCancel");
    assert_eq!(editor.state.numeric_draft, "-");
    editor.action("Particle2DCurveCancel");

    editor.action("Particle2DFoldTrails");
    editor.action("Particle2DTrailsEditGradient");
    assert!(particles::curve_open(&editor.state) && !particles::curve_changed(&editor.state));
    let depth = editor.history();
    editor.action("Particle2DCurveInsert");
    editor.action("ResetDefaultSceneBtn");
    draft_prompt(&editor);
    editor.action("SceneLeaveDiscard");
    assert_eq!(title(&editor.state), "Unsaved Scene Changes");
    editor.action("SceneLeaveCancel");
    editor.action("SaveSceneBtn");
    assert!(particles::curve_changed(&editor.state) && !editor.state.scene_dirty);
    assert_eq!(editor.history(), depth);
    assert_eq!(editor.app.world.get::<ParticleSystem2D>(entity), Some(&original));
    let path = editor.state.active_scene_path.clone().unwrap();
    request(Action::Open(path), &mut editor.state, &mut editor.app, None);
    draft_prompt(&editor);
    editor.key(KeyCode::Tab, ModifiersState::empty());
    editor.key(KeyCode::Enter, ModifiersState::empty());
    assert!(!particles::curve_open(&editor.state));
    assert_eq!(editor.history(), 0);
    assert_eq!(editor.app.world.query::<&ParticleSystem2D>().single(&editor.app.world).unwrap(), &original);
}

#[test]
fn gradient_picker_and_project_leave_keep_unapplied_color_until_apply() {
    let mut editor = Editor::dirty();
    let entity = editor.state.selected.unwrap();
    editor.app.world.entity_mut(entity).insert(ParticleSystem2D::default());
    editor.action("Particle2DColorCurve");
    editor.action("Particle2DGradientColor");
    assert!(!particles::curve_changed(&editor.state));
    let rgba = [0.5, 0.6, 0.25, 0.4];
    particles::stage_color(&mut editor.state, rgba);
    request(Action::Project("AnotherProject".into()), &mut editor.state, &mut editor.app, None);
    draft_prompt(&editor);
    editor.key(KeyCode::Escape, ModifiersState::empty());
    assert_eq!(editor.state.open_menu, crate::state::OpenMenu::ColorPicker);
    assert_eq!(particles::picker_color(&editor.state), rgba);
    editor.action("Particle2DColorApply");
    assert!(particles::curve_changed(&editor.state));
    let depth = editor.history();
    editor.action("Particle2DCurveApply");
    assert!(!particles::curve_open(&editor.state));
    assert_eq!(editor.history(), depth + 1);
    assert_eq!(editor.app.world.get::<ParticleSystem2D>(entity).unwrap().color_gradient[0].value, rgba);
}

#[test]
fn particle_3d_curve_and_gradient_require_explicit_discard_only_when_changed() {
    let mut editor = Editor::dirty();
    let entity = editor.state.selected.unwrap();
    editor.app.world.entity_mut(entity).insert(ParticleSystem3D::default());
    editor.action("SaveSceneBtn");
    assert!(!editor.state.scene_dirty);
    let depth = editor.history();
    for (curve, key) in [("Particle3DSizeCurve", "Particle3DField_key.multiplier"),
        ("Particle3DColorCurve", "Particle3DField_key.rgba[3]")] {
        editor.action(curve);
        editor.action(key);
        let original = editor.state.numeric_draft.clone();
        editor.state.numeric_draft = "0.375".into();
        editor.exit();
        draft_prompt(&editor);
        editor.click("SceneLeaveCancel");
        assert_eq!(editor.state.numeric_draft, "0.375");
        editor.action("Particle3DCurveNext");
        assert!(particles_3d::curve_changed(&editor.state));
        editor.action("Particle3DCurvePrevious");
        editor.action(key);
        editor.state.numeric_draft = original;
        editor.action("Particle3DCurveNext");
        assert!(!particles_3d::curve_changed(&editor.state));
        editor.action("Particle3DCurveCancel");
    }
    assert_eq!(editor.history(), depth);
    editor.action("Particle3DSizeCurve");
    editor.exit();
    assert_eq!(editor.state.window_action.take(), Some(WindowAction::CloseConfirmed));
    editor.action("Particle3DField_key.multiplier");
    editor.state.numeric_draft = "1.5".into();
    editor.exit();
    draft_prompt(&editor);
    editor.action("SceneLeaveDiscard");
    assert_eq!(editor.state.window_action.take(), Some(WindowAction::CloseConfirmed));
    assert_eq!(editor.history(), depth);
}

#[test]
fn particle_mask_survives_mixer_cancel_and_applies_one_transaction() {
    use particles::collision::popup;
    let mut editor = Editor::dirty();
    let entity = editor.state.selected.unwrap();
    let mut original = ParticleSystem2D::default();
    original.collision.enabled = true;
    original.collision.collides_with = 1;
    editor.app.world.entity_mut(entity).insert(original.clone());
    editor.state.mixer.asset.scene_load_policy = me_project::audio_mixer::SceneLoadMixerPolicy::KeepCurrentSnapshot;
    let depth = editor.history();
    editor.action("Particle2DCollisionMask");
    assert!(!popup::changed(&editor.state));
    assert!(popup::press("P2ColPopupLayer_31", &mut editor.state, &mut editor.app));
    editor.exit();
    draft_prompt(&editor);
    editor.action("SceneLeaveDiscard");
    assert_eq!(editor.state.active_modal, ActiveModal::AudioMixerLeave);
    editor.input.handle_window_focus_lost(&mut editor.state, &mut editor.app);
    editor.key(KeyCode::Escape, ModifiersState::empty());
    assert!(editor.state.mixer.dirty() && popup::changed(&editor.state));
    assert_eq!(editor.app.world.get::<ParticleSystem2D>(entity), Some(&original));
    assert!(popup::press("P2ColPopupApply", &mut editor.state, &mut editor.app));
    assert_eq!(editor.app.world.get::<ParticleSystem2D>(entity).unwrap().collision.collides_with, 1 | (1 << 31));
    assert_eq!(editor.history(), depth + 1);
}

#[test]
fn inspector_color_popups_survive_system_close_cancel_and_mixer_cancel() {
    use me_render::{LineRenderer2D, TrailRenderer2D};
    use me_scene::{UiImage, UiImageLinearGradient, UiRawImage, UiShadow};
    for (open, cancel) in [
        ("UiImageGradientStart", "UiImageGradientCancel"),
        ("OpenColor_UiRawImage", "RawImageCancelTint"),
        ("OpenColor_UiShadow", "CgeColorCancel"),
        ("Line2DColor", "Line2DCancelColor"),
        ("Trail2DHeadColor", "Trail2DColorCancel"),
        ("Particle2DStartColor", "Particle2DColorCancel"),
    ] {
        let mut editor = Editor::dirty();
        let entity = editor.state.selected.unwrap();
        let mut host = editor.app.world.entity_mut(entity);
        match open {
            "UiImageGradientStart" => { host.insert(UiImage { linear_gradient: Some(UiImageLinearGradient::default()), ..Default::default() }); }
            "OpenColor_UiRawImage" => { host.insert(UiRawImage::default()); }
            "OpenColor_UiShadow" => { host.insert((UiImage::default(), UiShadow::default())); }
            "Line2DColor" => { host.insert(LineRenderer2D::default()); }
            "Trail2DHeadColor" => { host.insert(TrailRenderer2D::default()); }
            _ => { host.insert(ParticleSystem2D::default()); }
        }
        let depth = editor.history();
        editor.state.scene_dirty = false;
        editor.action(open);
        assert_eq!(editor.state.open_menu, OpenMenu::ColorPicker, "{open}");
        assert!(inspector_draft(&editor.state, &editor.app).is_none(), "{open}");
        let rgba = [0.25, 0.5, 0.75, 0.125];
        crate::color_picker::apply_color(&mut editor.app, &mut editor.state, rgba);
        editor.exit();
        draft_prompt(&editor);
        editor.input.handle_window_focus_lost(&mut editor.state, &mut editor.app);
        editor.key(KeyCode::Escape, ModifiersState::empty());
        assert_eq!(editor.state.open_menu, OpenMenu::ColorPicker, "{open}");
        assert_eq!(crate::color_picker::current_color(&editor.app, &editor.state), rgba, "{open}");

        editor.state.mixer.asset.scene_load_policy = me_project::audio_mixer::SceneLoadMixerPolicy::KeepCurrentSnapshot;
        editor.exit();
        draft_prompt(&editor);
        editor.action("SceneLeaveDiscard");
        assert_eq!(editor.state.active_modal, ActiveModal::AudioMixerLeave, "{open}");
        editor.action("MixerLeaveCancel");
        assert_eq!(editor.state.open_menu, OpenMenu::ColorPicker, "{open}");
        assert_eq!(crate::color_picker::current_color(&editor.app, &editor.state), rgba, "{open}");
        editor.action(cancel);
        assert!(inspector_draft(&editor.state, &editor.app).is_none(), "{open}");
        assert!(!editor.state.scene_dirty && editor.state.window_action.is_none(), "{open}");
        assert_eq!(editor.history(), depth, "{open}");
    }
}
