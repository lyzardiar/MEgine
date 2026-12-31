use super::*;
use crate::{controls::EditorInputController, menu_engine::MenuEntry, workspace::find_rect};
use me_anim::CurveInterpMode;
use me_anim::anim2d::{GenericProperty, KeyCurve2D, SpriteFrameRef, Track2D};
use me_audio::AudioSource;
use me_render::{Camera3D, MeshRenderer, PointLight, PostProcessVolume3D};
use me_ui::UiTree;
use winit::event::{ElementState, MouseButton};
use winit::keyboard::KeyCode;

fn setup() -> (EditorState, App, AssetGuid) {
    let mut app = crate::build_editor_app(true);
    let mut state = EditorState::default();
    let owner = app.world.spawn((
        me_scene::SceneName("Actor".into()),
        me_ecs::LocalTransform { scale: [1.5, 2.0, 0.5], ..Default::default() },
        MeshRenderer { base_color: [0.2, 0.4, 0.8, 0.9], roughness: 0.35, metallic: 0.6, emissive: [0.0, 1.2, 0.3], ..Default::default() },
        PointLight { color: [0.9, 0.7, 0.5], intensity: 4.5, range: 9.0 },
        Camera3D::default(),
        AudioSource::default(),
        PostProcessVolume3D { weight: 0.75, ..Default::default() },
        AnimationPlayer2D::default(),
    )).id();
    let guid = AssetGuid::from_hash(b"curves-generic-tests");
    let reference = ClipRef { guid, path: "Test.anim2d.ron".into() };
    state.anim2d.documents.insert(guid, History::new(AnimationClip2D::default(), String::new()));
    state.anim2d.active = Some(reference);
    state.selected = Some(owner);
    state.anim2d.owner = Some(owner);
    state.focus_panel = FocusPanel::Timeline;
    (state, app, guid)
}

fn build_tree(state: &EditorState, app: &App) -> UiTree {
    let mut tree = UiTree::new();
    let root = crate::timeline_2d_panel::build(&mut tree, app, state, 1100.0, 600.0);
    tree.set_root(root);
    tree.compute_layout(1100.0, 600.0);
    tree
}

fn flatten_menu_ids(entries: &[MenuEntry], out: &mut Vec<String>) {
    for entry in entries {
        match entry {
            MenuEntry::Item { id, .. } => out.push(id.clone()),
            MenuEntry::Submenu { id, children, .. } => {
                out.push(id.clone());
                flatten_menu_ids(children, out);
            }
            MenuEntry::Separator => {}
        }
    }
}

fn assert_ron_roundtrip(state: &EditorState) {
    let active = clip(state).unwrap();
    let text = active.to_ron().expect("clip should serialize cleanly");
    let (decoded, diagnostics) = AnimationClip2D::from_ron(&text).expect("clip should deserialize cleanly");
    assert!(diagnostics.is_empty(), "unexpected diagnostics: {diagnostics:?}");
    assert_eq!(&decoded, active);
}

#[test]
fn curve_row_expands_mode_buttons_toggle_handles_and_tangent_drag_undo_cancel() {
    let (mut state, mut app, guid) = setup();
    state.anim2d.edit(|c| {
        let mut kind = TrackProperty2D::SpriteOpacity.empty_kind();
        assert!(kind.upsert_key(0, TrackValue2D::Opacity(0.2)));
        assert!(kind.upsert_key(30, TrackValue2D::Opacity(0.5)));
        assert!(kind.upsert_key(60, TrackValue2D::Opacity(0.8)));
        c.tracks.push(Track2D::new(0, kind));
    });
    assert!(command("Btn_Tl2dView", &mut state, &mut app));

    // Unselected row keeps compact height.
    let tree = build_tree(&state, &app);
    assert_eq!(find_rect(&tree, "Tl2dRow_0").unwrap().height, curve_tangents::ROW_NORMAL);
    assert!(find_rect(&tree, "Tl2dTangentFooter").is_none());

    // Selecting a key expands the curve row and exposes mode/slope controls.
    state.anim2d.selection = Some(KeySelection { track: 0, tick: Some(0) });
    assert!(command("Btn_Tl2dKeyMode_1", &mut state, &mut app)); // Smooth on key 0
    state.anim2d.selection = Some(KeySelection { track: 0, tick: Some(30) });
    state.anim2d.curve_axis = Some(0);
    assert!(command("Btn_Tl2dKeyMode_1", &mut state, &mut app)); // Smooth on key 30
    let tree = build_tree(&state, &app);
    assert_eq!(find_rect(&tree, "Tl2dRow_0").unwrap().height, curve_tangents::SELECTED_CURVE_ROW);
    assert!(find_rect(&tree, "Tl2dTangentFooter").is_some());
    assert!(find_rect(&tree, "Tl2dCurveTangent_0").is_some());
    assert!(find_rect(&tree, "Tl2dCurveTangent_1").is_some());

    // Linear & Constant hide outgoing tangent handle.
    assert!(command("Btn_Tl2dKeyMode_2", &mut state, &mut app));
    let tree = build_tree(&state, &app);
    assert!(find_rect(&tree, "Tl2dCurveTangent_0").is_some());
    assert!(find_rect(&tree, "Tl2dCurveTangent_1").is_none());
    assert!(command("Btn_Tl2dKeyMode_3", &mut state, &mut app));
    assert!(find_rect(&build_tree(&state, &app), "Tl2dCurveTangent_1").is_none());
    assert!(command("Btn_Tl2dKeyMode_1", &mut state, &mut app));

    // Real pointer drag on Out handle previews via draft_clip, locks Y range, and commits single undo.
    let tree = build_tree(&state, &app);
    let handle = find_rect(&tree, "Tl2dCurveTangent_1").unwrap();
    let start = [handle.x + handle.width * 0.5, handle.y + handle.height * 0.5];
    let mut input = EditorInputController::default();
    let before = clip(&state).unwrap().clone();
    let undo_before = state.anim2d.documents[&guid].lengths().0;
    input.handle_cursor_moved(start[0], start[1], Some(&tree), &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    let moved = [start[0], start[1] - 18.0];
    input.handle_cursor_moved(moved[0], moved[1], Some(&tree), &mut state, &mut app);
    assert_eq!(clip(&state), Some(&before));
    assert_eq!(curve::range(&state, 0, 0), Some([0.0, 1.0]));
    let drafted = curve::draft_clip(&state, guid).expect("tangent drag must populate draft_clip");
    let draft_slope = drafted.tracks[0].key_curve(30).out_tangent[0].expect("draft out tangent");
    assert!(draft_slope > 0.0, "dragging upward must produce positive slope, got {draft_slope}");
    assert_eq!(state.anim2d.documents[&guid].lengths().0, undo_before);

    input.handle_mouse_button(MouseButton::Left, ElementState::Released, &tree, &mut state, &mut app, None);
    assert_eq!(state.anim2d.documents[&guid].lengths().0, undo_before + 1);
    assert_eq!(clip(&state).unwrap().tracks[0].key_curve(30).out_tangent[0], Some(draft_slope));
    assert_ron_roundtrip(&state);

    // Undo restores exact prior state.
    assert!(key(KeyCode::KeyZ, true, &mut state, &mut app));
    assert_eq!(clip(&state), Some(&before));

    // Escape cancels tangent drag without pushing undo history.
    state.anim2d.selection = Some(KeySelection { track: 0, tick: Some(30) });
    state.anim2d.curve_axis = Some(0);
    let tree = build_tree(&state, &app);
    let handle = find_rect(&tree, "Tl2dCurveTangent_1").unwrap();
    let start = [handle.x + handle.width * 0.5, handle.y + handle.height * 0.5];
    let undo_now = state.anim2d.documents[&guid].lengths().0;
    input.handle_cursor_moved(start[0], start[1], Some(&tree), &mut state, &mut app);
    input.handle_mouse_button(MouseButton::Left, ElementState::Pressed, &tree, &mut state, &mut app, None);
    input.handle_cursor_moved(start[0], start[1] - 14.0, Some(&tree), &mut state, &mut app);
    assert!(curve::draft_clip(&state, guid).is_some());
    assert!(input.dismiss_editor_escape(&mut state, &mut app));
    assert!(curve::draft_clip(&state, guid).is_none());
    assert_eq!(state.anim2d.documents[&guid].lengths().0, undo_now);
    assert_eq!(clip(&state), Some(&before));

    // Numeric slope fields accept float and clear with "auto".
    state.anim2d.selection = Some(KeySelection { track: 0, tick: Some(30) });
    state.numeric_draft = "1.5".into();
    assert!(commit_field(&mut state, &mut app, curve_tangents::IN_SLOPE_FIELD));
    assert_eq!(clip(&state).unwrap().tracks[0].key_curve(30).in_tangent[0], Some(1.5));
    state.numeric_draft = "auto".into();
    assert!(commit_field(&mut state, &mut app, curve_tangents::IN_SLOPE_FIELD));
    assert_eq!(clip(&state).unwrap().tracks[0].key_curve(30).in_tangent[0], None);
}

#[test]
fn bone_rotation_axis_hides_tangent_handles_and_discrete_track_hides_controls() {
    let (mut state, mut app, guid) = setup();
    state.anim2d.edit(|c| {
        let mut bone = TrackProperty2D::BonePose2D(1).empty_kind();
        assert!(bone.upsert_key(0, TrackValue2D::BonePose2D(me_base::JointPose2D::default())));
        assert!(bone.upsert_key(60, TrackValue2D::BonePose2D(me_base::JointPose2D { translation: [10.0, 0.0], rotation_deg: 90.0, ..Default::default() })));
        let mut bone_track = Track2D::new(0, bone);
        assert!(bone_track.set_key_curve(0, KeyCurve2D { mode: Some(CurveInterpMode::Smooth), ..Default::default() }));
        c.tracks.push(bone_track);

        let mut frame = TrackProperty2D::SpriteFrame.empty_kind();
        assert!(frame.upsert_key(0, TrackValue2D::SpriteFrame(SpriteFrameRef { sprite_guid: AssetGuid::from_hash(b"spr"), sprite_path: "a.png".into(), sprite_slice_id: 0 })));
        c.tracks.push(Track2D::new(0, frame));
    });
    state.skin2d.expanded.insert((guid, 0, 1));
    assert!(command("Btn_Tl2dView", &mut state, &mut app));

    // Translation X axis supports tangents.
    state.anim2d.selection = Some(KeySelection { track: 0, tick: Some(0) });
    state.anim2d.curve_axis = Some(0);
    let tree = build_tree(&state, &app);
    assert!(find_rect(&tree, "Tl2dCurveTangent_1").is_some());
    assert!(find_rect(&tree, curve_tangents::OUT_SLOPE_FIELD).is_some());

    // Rotation axis (2) keeps mode buttons but hides slope fields & handles.
    state.anim2d.curve_axis = Some(2);
    let tree = build_tree(&state, &app);
    assert!(find_rect(&tree, "Btn_Tl2dKeyMode_1").is_some());
    assert!(find_rect(&tree, "Tl2dCurveTangent_1").is_none());
    assert!(find_rect(&tree, curve_tangents::IN_SLOPE_FIELD).is_none());
    assert!(find_rect(&tree, curve_tangents::OUT_SLOPE_FIELD).is_none());

    // Discrete SpriteFrame hides tangent footer completely.
    state.anim2d.selection = Some(KeySelection { track: 1, tick: Some(0) });
    let tree = build_tree(&state, &app);
    assert!(find_rect(&tree, "Tl2dTangentFooter").is_none());
}

#[test]
fn move_delete_and_clamp_duration_sync_key_curves_and_roundtrip_ron() {
    let (mut state, mut app, _) = setup();
    state.anim2d.edit(|c| {
        let mut kind = TrackProperty2D::SpriteOpacity.empty_kind();
        for (tick, v) in [(0, 0.1), (30, 0.5), (50, 0.9)] {
            assert!(kind.upsert_key(tick, TrackValue2D::Opacity(v)));
        }
        let mut track = Track2D::new(0, kind);
        assert!(track.set_key_curve(30, KeyCurve2D { mode: Some(CurveInterpMode::Smooth), out_tangent: [Some(0.8), None, None, None, None], ..Default::default() }));
        assert!(track.set_key_curve(50, KeyCurve2D { mode: Some(CurveInterpMode::Linear), in_tangent: [Some(0.4), None, None, None, None], ..Default::default() }));
        c.tracks.push(track);
    });

    // Move key 30 -> 25 via tick field.
    state.anim2d.selection = Some(KeySelection { track: 0, tick: Some(30) });
    state.numeric_draft = "25".into();
    assert!(commit_field(&mut state, &mut app, "Input_Tl2dBoneTick"));
    let t = &clip(&state).unwrap().tracks[0];
    assert_eq!(t.key_curve(30), KeyCurve2D::default());
    assert_eq!(t.key_curve(25).out_tangent[0], Some(0.8));
    assert_ron_roundtrip(&state);

    // Clamp duration to 40 migrates key 50 and its key_curve to 40.
    events::clamp_duration(&mut state, 40);
    let t = &clip(&state).unwrap().tracks[0];
    assert_eq!(t.kind.key_ticks(), [0, 25, 40]);
    assert_eq!(t.key_curve(40).in_tangent[0], Some(0.4));
    assert!(t.key_curves.iter().all(|e| e.tick <= 40));
    assert_ron_roundtrip(&state);

    // Delete key 25 removes its key_curve too.
    state.anim2d.selection = Some(KeySelection { track: 0, tick: Some(25) });
    assert!(key(KeyCode::Delete, false, &mut state, &mut app));
    let t = &clip(&state).unwrap().tracks[0];
    assert_eq!(t.kind.key_ticks(), [0, 40]);
    assert!(t.key_curves.iter().all(|e| e.tick != 25));
    assert_ron_roundtrip(&state);
}

#[test]
fn generic_properties_menu_author_fields_color_curves_and_roundtrip() {
    let (mut state, mut app, _) = setup();
    let entries = commands::pick_entries(&state, &app, "Btn_Tl2dSlotTrack_0").expect("slot track menu");
    let mut ids = Vec::new();
    flatten_menu_ids(&entries, &mut ids);
    for i in 0..11 {
        assert!(ids.contains(&format!("Anim2dAddTrack_0_{i}")), "built-in index {i} missing");
    }
    assert!(ids.contains(&"Tl2dGenericProps_0".to_owned()));
    for i in 0..GenericProperty::ALL.len() {
        assert!(ids.contains(&format!("Anim2dAddGenericTrack_0_{i}")), "generic index {i} missing");
    }

    let targets = [
        (GenericProperty::MeshRoughness, TrackValue2D::Scalar(0.35)),
        (GenericProperty::PointLightIntensity, TrackValue2D::Scalar(4.5)),
        (GenericProperty::MeshBaseColor, TrackValue2D::Vec3([0.2, 0.4, 0.8])),
        (GenericProperty::LocalScale, TrackValue2D::Vec3([1.5, 2.0, 0.5])),
    ];
    for (track_idx, (prop, expected)) in targets.into_iter().enumerate() {
        let idx = GenericProperty::ALL.iter().position(|&p| p == prop).unwrap();
        assert!(command(&format!("Anim2dAddGenericTrack_0_{idx}"), &mut state, &mut app));
        assert!(command("Btn_Tl2dAddKey", &mut state, &mut app));
        let track = &clip(&state).unwrap().tracks[track_idx];
        assert_eq!(track.kind.property(), TrackProperty2D::Generic(prop));
        assert_eq!(track.sample_value_at_tick(0.0, 60), Some(expected));
    }

    // Edit MeshBaseColor via color helper (direct component RGB, no sRGB conversion).
    state.anim2d.selection = Some(KeySelection { track: 2, tick: Some(0) });
    assert_eq!(key_color(&state), Some([0.2, 0.4, 0.8, 1.0]));
    set_key_color(&mut state, [0.1, 0.5, 0.9, 1.0]);
    assert_eq!(clip(&state).unwrap().tracks[2].sample_value_at_tick(0.0, 60), Some(TrackValue2D::Vec3([0.1, 0.5, 0.9])));
    let tree = build_tree(&state, &app);
    assert!(find_rect(&tree, "Btn_Tl2dRgb").is_some());

    // Add second key on PointLightIntensity, apply Smooth tangent, verify Hermite sampling.
    state.anim2d.selection = Some(KeySelection { track: 1, tick: Some(0) });
    state.anim2d.seek(60);
    assert!(command("Btn_Tl2dAddKey", &mut state, &mut app));
    state.numeric_draft = "10.0".into();
    assert!(commit_field(&mut state, &mut app, "Input_Tl2dValue_0"));
    assert!(command("Btn_Tl2dView", &mut state, &mut app));
    state.anim2d.selection = Some(KeySelection { track: 1, tick: Some(0) });
    assert!(command("Btn_Tl2dKeyMode_1", &mut state, &mut app));
    state.numeric_draft = "20.0".into();
    assert!(commit_field(&mut state, &mut app, curve_tangents::OUT_SLOPE_FIELD));
    let mid_linear = 0.5 * (4.5_f32 + 10.0);
    let Some(TrackValue2D::Scalar(mid_curved)) = clip(&state).unwrap().tracks[1].sample_value_at_tick(30.0, 60) else {
        panic!("expected scalar sample");
    };
    assert!(mid_curved > mid_linear, "positive out tangent should bow curve above linear midpoint: {mid_curved} vs {mid_linear}");
    assert_ron_roundtrip(&state);
}
